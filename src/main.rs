//! CLI SEMAR.
//!
//! - `semar` — langsung jalan: sandbox bawaan ~/semar-sandbox,
//!   panel dibuka di browser bawaan (klik dua kali semar.exe juga)
//! - `semar serve [--sandbox DIR] [--allow-app nama=/path/absolut]...`
//! - `semar demo` — bukti ujung-ke-ujung di proses yang sama
//! - `semar check [--allow-app nama=/path/absolut]... <perintah...>`
//! - `semar stop|reset --port N --token-file BERKAS` — kendali HUD
//!   (token hanya lewat berkas token atau SEMAR_TOKEN; `--token`
//!   di baris perintah ditolak karena terlihat di daftar proses)

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use semar::catalog::{render_catalog, split_compound, validate_allow_dir};
use semar::command::{
    classify_command, classify_command_with_context, parse_command, parse_follow_up, Classification,
};
use semar::engine::{
    app_path_is_sensitive, validate_allow_app, AllowApp, Engine, Launcher, SystemLauncher,
};
use semar::mandor::{
    execute_plan, execute_plan_replan, fetch_plan, fetch_plan_routed, plan_display, AnggaranTugas,
    HttpPlanner, MandorConfig, MandorReplanHook, PatchRequest, PlanRequest, Planner,
    RingkasanKegagalan,
};
use semar::otak::{OtakConfig, OtakStore, Provider};
use semar::routing::{classify as classify_goal, estimate_tokens, LocalMatch, MAX_TOKEN_BUDGET};
use semar::sandbox::Sandbox;
use semar::server::Server;
use semar::voice::{speak_system_profile, system_tts_backend, CommandSource, VoiceProfile};

fn print_help() {
    println!(
        "SEMAR — asisten kontrol komputer tanpa izin: semua perintah persis langsung jalan.\n\
         \n\
         Pakai:\n\
         \x20 semar                          (langsung jalan + panel dibuka)\n\
         \x20 semar serve [--sandbox DIR] [--allow-app nama=/path/absolut]...\n\
         \x20       [--bridge-url http://127.0.0.1:PORT/plan] [--bridge-token-file BERKAS]\n\
         \x20       [--mcp-allow tool1,tool2] [--a2a-allow agen1,agen2]\n\
         \x20       [--mcp-budget N] [--a2a-budget N]  (allowlist MCP/A2A pemilik;\n\
         \x20        alternatif env SEMAR_MCP_ALLOW/SEMAR_A2A_ALLOW/SEMAR_MCP_BUDGET/\n\
         \x20        SEMAR_A2A_BUDGET; pin hash tetap wajib cocok)\n\
         \x20 semar otak <tujuan...>         (tujuan bahasa bebas: otak lokal dulu, guru opsional bila perlu\n\
         \x20       panel; bridge lama bila --bridge-url diberikan)\n\
         \x20 semar demo\n\
         \x20 semar check [--allow-app nama=/path/absolut]... <perintah...>\n\
         \x20 semar routing [--allow-app nama=/path/absolut]... <tujuan...>\n\
         \x20       (tampilkan rute lokal/klarifikasi/model + byte payload;\n\
         \x20        tidak mengirim apa pun)\n\
         \x20 Flag katalog (serve/otak/check/routing): --allow-dir nama=/path/absolut\n\
         \x20       (folder hanya-baca ter-pin), --alias-file BERKAS (di luar sandbox),\n\
         \x20       --tz-offset +07:00 (offset zona jam/alarm/briefing),\n\
         \x20       --privasi-lokal (mode privasi nyala: nol egress bridge),\n\
         \x20       --anggaran-token N (plafon token estimasi per tugas guru kepintaran)\n\
         \x20 semar say [--suara robot] <teks...>\n\
         \x20       (SEMAR membacakan teks dengan suara robot\n\
         \x20        pria wayang Semar, satu-satunya suara)\n\
         \x20 semar voice-check                (cek kesiapan suara)\n\
         \x20 semar benchmark [jumlah]         (benchmark + red-team deterministik)\n\
         \x20 semar eval-indonesia [--jsonl BERKAS]  (eval ratusan skenario Indonesia headless)\n\
         \x20 semar mcp --sandbox DIR          (server MCP JSON-RPC stdio)\n\
         \x20 semar ocr-layar                  (baca teks layar, OCR lokal)\n\
         \x20 semar --bench-pilot-nyata [--sampel N] [model...]\n\
         \x20       (benchmark VLM Ollama lokal nyata mock:false, p50/p95;\n\
         \x20        contoh: semar --bench-pilot-nyata qwen2.5vl:3b qwen2.5vl:7b)\n\
         \x20 semar transkrip-offline <wav>    (transkrip suara lokal)\n\
         \x20 semar dom-browser <ws-url>       (DOM terindeks CDP loopback)\n\
         \x20 semar tray                       (menu + keadaan tray)\n\
         \x20 semar hw-info                    (info perangkat keras + profil yang disarankan)\n\
         \x20 semar cek-update <versi>         (bandingkan versi ini dengan <versi>; hanya cek, tidak mengunduh)\n\
         \x20 semar --version                  (versi)\n\
         \x20 semar stop --port N --token-file BERKAS\n\
         \x20 semar reset --port N --token-file BERKAS\n\
         \n\
         Perintah teks (Indonesia/Inggris):\n\
         \x20 status | berhenti/stop | reset\n\
         \x20 notifikasi/notify <teks>\n\
         \x20 daftar/list file\n\
         \x20 baca/read <path-di-sandbox>\n\
         \x20 buat/create file <path> <isi...>   (berisiko: langsung jalan)\n\
         \x20 buka/open <aplikasi umum>        (chrome, kalkulator, file explorer,\n\
         \x20       word, pengaturan, paint, cmd, powershell, ... tanpa daftar manual)\n\
         \x20 buka/open https://...              (berisiko: langsung jalan)\n\
         \x20 ketik/type <teks> | tekan/press <tombol> | klik/click kiri|kanan [ganda] [x y]\n\
         \x20 kursor <x> <y> | gulir/scroll atas|bawah | fokus/focus <aplikasi>\n\
         \x20 tutup/close <aplikasi> | volume naik|turun|bisu|nyala|toggle|status | pengaturan [halaman]\n\
         \x20 daftar jendela | jendela aktif | daftar elemen   (sepele: baca keadaan)\n\
         \x20 aktifkan tombol <nama> | ketik di kolom <nama> <teks>  (berisiko)\n\
         \x20 aktifkan elemen 38 | isi elemen 38 dengan <teks>  (bernomor, lokal)\n\
         \x20 tangkap layar <path.png>   (berisiko, sandbox saja)\n\
         \n\
         Suara: buka HUD lalu klik \"Bicara ke SEMAR\" (Chrome/Edge,\n\
         Bahasa Indonesia). SEMAR menjawab dengan suara robot\n\
         pria wayang Semar; suara siapa pun\n\
         yang terdengar langsung bisa memerintah apa pun.\n\
         Tanpa izin sama sekali: shell, hapus, kata sandi/OTP, uang,\n\
         URL lokal/privat, DevTools, terminal, dan berkas operasional\n\
         Windows langsung jalan. Token HUD adalah kendali penuh;\n\
         jangan bagikan token.\n\
         Kode keluar check: 0 sepele, 2 berisiko, 3 klarifikasi, 1 galat.\n\
         Otak lokal selalu bekerja tanpa kunci. Upgrade kepintaran opsional: tempel API key sekali di panel (NVIDIA/Gemini/OpenAI/Claude/OpenRouter/Groq/Cerebras/Together/DeepSeek/Mistral/xAI/Cloudflare/Lokal (Ollama)/kustom),\n\
         tes sambungan, simpan; kunci tersimpan lokal dan tidak ditampilkan lagi.\n\
         Kunci penghubung bridge lama hanya bila --bridge-url dipakai: jalur utama\n\
         --bridge-token-file BERKAS (path berkas token pilihan Bos;\n\
         di Unix berizin 0600, di Windows bukan symlink/hardlink dan\n\
         ACL-nya tanggung jawab pemilik), alternatifnya variabel\n\
         SEMAR_BRIDGE_TOKEN (nama lama tetap diterima diam-diam).\n\
         Bila keduanya ada, berkas token menang dan variabel\n\
         lingkungan diabaikan; berkas yang disebut wajib sah, variabel\n\
         tidak jadi cadangan diam-diam. Nilai kunci tidak pernah\n\
         ditampilkan di HUD, log, atau pesan galat.\n\
         Token stop/reset wajib: --token-file BERKAS atau SEMAR_TOKEN,\n\
         berkas token menang atas variabel lingkungan;\n\
         --token di baris perintah ditolak. Berkas token wajib berkas\n\
         biasa (bukan symlink/hardlink/FIFO), maksimum 4096 byte; di\n\
         Unix berizin 0600, di Windows ACL tanggung jawab pemilik.\n\
         Demo tidak butuh kunci/bridge: semar demo"
    );
    // Daftar perintah dari satu tabel katalog yang sama dengan
    // perintah "daftar perintah" di HUD.
    println!("\n{}", render_catalog());
}

fn parse_allow_app(spec: &str, apps: &mut BTreeMap<String, AllowApp>) -> Result<(), String> {
    let (name, path) = spec
        .split_once('=')
        .ok_or_else(|| format!("--allow-app harus berbentuk nama=/path/absolut: {spec}"))?;
    let name = name.to_ascii_lowercase();
    if apps.contains_key(&name) {
        return Err(format!("--allow-app '{name}' dobel"));
    }
    if path.starts_with("--") {
        return Err(format!("--allow-app '{name}' path tidak valid: {path}"));
    }
    let app = AllowApp {
        path: PathBuf::from(path),
        args: Vec::new(),
    };
    // Jalur validasi yang sama untuk serve dan check.
    validate_allow_app(&name, &app)?;
    // Di CLI, aplikasi terdaftar wajib benar-benar ada: check tidak boleh
    // bilang SEPELE untuk path yang tidak ada.
    let meta = std::fs::metadata(&app.path).map_err(|_| {
        format!(
            "aplikasi '{name}' tidak ditemukan di {}",
            app.path.display()
        )
    })?;
    if !meta.is_file() {
        return Err(format!("aplikasi '{name}' bukan berkas biasa"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(format!("aplikasi '{name}' tidak bisa dieksekusi"));
        }
    }
    apps.insert(name, app);
    Ok(())
}

/// Flag katalog harian operator: folder hanya-baca ter-pin,
/// berkas alias di luar sandbox, offset zona tetap.
#[derive(Default)]
struct CatalogFlags {
    dirs: Vec<(String, PathBuf)>,
    alias_file: Option<PathBuf>,
    tz_offset_minutes: Option<i32>,
    privacy_local: bool,
    token_budget: Option<u64>,
}

impl CatalogFlags {
    fn parse_dir(&mut self, spec: &str) -> Result<(), String> {
        let (name, path) = spec
            .split_once('=')
            .ok_or_else(|| format!("--allow-dir harus berbentuk nama=/path/absolut: {spec}"))?;
        if path.starts_with("--") {
            return Err(format!("--allow-dir '{name}' path tidak valid: {path}"));
        }
        let dir = validate_allow_dir(name, Path::new(path))?;
        if self.dirs.iter().any(|(existing, _)| existing == &dir.name) {
            return Err(format!("--allow-dir '{}' dobel", dir.name));
        }
        self.dirs.push((dir.name, PathBuf::from(path)));
        Ok(())
    }

    fn parse_tz(&mut self, spec: &str) -> Result<(), String> {
        if self.tz_offset_minutes.is_some() {
            return Err("--tz-offset dobel".to_string());
        }
        let (sign, rest) = match spec.strip_prefix('+') {
            Some(rest) => (1, rest),
            None => match spec.strip_prefix('-') {
                Some(rest) => (-1, rest),
                None => return Err(format!("--tz-offset harus +HH:MM/-HH:MM: {spec}")),
            },
        };
        let (hours, minutes) = rest
            .split_once(':')
            .ok_or_else(|| format!("--tz-offset harus +HH:MM/-HH:MM: {spec}"))?;
        let hours: i32 = hours
            .parse()
            .map_err(|_| format!("--tz-offset tidak valid: {spec}"))?;
        let minutes: i32 = minutes
            .parse()
            .map_err(|_| format!("--tz-offset tidak valid: {spec}"))?;
        if !(0..=14).contains(&hours) || !(0..=59).contains(&minutes) {
            return Err(format!("--tz-offset di luar jangkauan: {spec}"));
        }
        self.tz_offset_minutes = Some(sign * (hours * 60 + minutes));
        Ok(())
    }

    fn apply(&self, engine: &Engine) -> Result<(), String> {
        for (name, path) in &self.dirs {
            engine.add_allow_dir(name, path)?;
        }
        if let Some(file) = &self.alias_file {
            engine.set_alias_file(file)?;
        }
        if let Some(offset) = self.tz_offset_minutes {
            engine.set_tz_offset_minutes(offset)?;
        }
        if let Some(budget) = self.token_budget {
            engine.set_token_budget(budget)?;
        }
        if self.privacy_local {
            // Saklar pemilik dari baris perintah: berlaku sebelum
            // server/planner dipakai, tersimpan di sandbox.
            engine.set_privacy(true)?;
        }
        Ok(())
    }

    fn dir_names(&self) -> BTreeSet<String> {
        self.dirs.iter().map(|(name, _)| name.clone()).collect()
    }

    fn aliases(&self) -> Result<BTreeMap<String, String>, String> {
        match &self.alias_file {
            Some(file) => semar::alias::load_aliases(file),
            None => Ok(BTreeMap::new()),
        }
    }
}

/// Ambil nilai flag katalog berikutnya; `Ok(true)` bila argumen
/// ini flag katalog dan sudah dikonsumsi.
fn consume_catalog_flag(
    args: &[String],
    i: &mut usize,
    flags: &mut CatalogFlags,
) -> Result<bool, String> {
    if args[*i] == "--privasi-lokal" {
        if flags.privacy_local {
            return Err("--privasi-lokal dobel".to_string());
        }
        flags.privacy_local = true;
        return Ok(true);
    }
    let (kind, need) = match args[*i].as_str() {
        "--allow-dir" => ("dir", "--allow-dir butuh nama=/path/absolut"),
        "--alias-file" => ("alias", "--alias-file butuh path berkas"),
        "--tz-offset" => ("tz", "--tz-offset butuh +HH:MM"),
        "--anggaran-token" => ("anggaran", "--anggaran-token butuh angka token estimasi"),
        _ => return Ok(false),
    };
    *i += 1;
    let value = args.get(*i).ok_or(need)?;
    if value.starts_with("--") && kind != "tz" {
        return Err(format!("{need}, bukan flag: {value}"));
    }
    match kind {
        "dir" => flags.parse_dir(value)?,
        "alias" => {
            if flags.alias_file.is_some() {
                return Err("--alias-file dobel".to_string());
            }
            flags.alias_file = Some(PathBuf::from(value));
        }
        "tz" => flags.parse_tz(value)?,
        _ => {
            if flags.token_budget.is_some() {
                return Err("--anggaran-token dobel".to_string());
            }
            let budget: u64 = value
                .parse()
                .map_err(|_| format!("--anggaran-token harus angka: {value}"))?;
            if budget == 0 || budget > MAX_TOKEN_BUDGET {
                return Err(format!(
                    "--anggaran-token wajib 1-{MAX_TOKEN_BUDGET}: {value}"
                ));
            }
            flags.token_budget = Some(budget);
        }
    }
    Ok(true)
}

/// Flag `open()` berbeda antar arsitektur/OS (sama seperti di
/// sandbox): nilai yang salah diam-diam mematikan O_NOFOLLOW, jadi
/// platform Unix tak dikenal gagal saat build, bukan lolos diam.
#[cfg(unix)]
mod oflags {
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
    ))]
    mod os {
        pub const NONBLOCK: i32 = 0o4000;
        pub const NOFOLLOW: i32 = 0o400000;
    }
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    mod os {
        pub const NONBLOCK: i32 = 0o4000;
        pub const NOFOLLOW: i32 = 0o100000;
    }
    #[cfg(target_os = "macos")]
    mod os {
        pub const NONBLOCK: i32 = 0x4;
        pub const NOFOLLOW: i32 = 0x100;
    }
    #[cfg(not(any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "riscv64",
                target_arch = "aarch64",
                target_arch = "arm"
            )
        )
    )))]
    compile_error!("flag open() belum diverifikasi untuk platform ini");
    pub use os::*;
}

/// Timpa isi String sebelum dibuang supaya token tidak tertinggal
/// utuh di memori bebas. Tanpa unsafe: byte String sendiri yang
/// ditulis ulang lewat Vec-nya.
fn scrub_string(value: String) {
    let mut bytes = value.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

fn scrub_bytes(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(&*bytes);
}

const MAX_TOKEN_FILE_BYTES: usize = 4096;

/// Petakan galat pemeriksaan hardlink Windows ke pesan berkas
/// token tanpa menyamarkan sebabnya: hardlink yang benar-benar
/// terdeteksi disebut hardlink, sedangkan kegagalan memeriksa
/// (mis. API GetFileInformationByHandle gagal) diteruskan apa
/// adanya. Keduanya tetap galat (fail-closed di pemanggil) dan
/// label berkas selalu disebut. Fungsi murni supaya pemetaan ini
/// bisa diuji tanpa Windows; di luar Windows hanya dipakai tes.
#[cfg(any(windows, test))]
fn token_hardlink_check_error(label: &str, cause: String) -> String {
    if cause == "berkas hardlink ditolak" {
        format!("{label} adalah hardlink, ditolak")
    } else {
        format!("{label} ditolak karena pemeriksaan hardlink gagal: {cause}")
    }
}

/// Baca berkas token dengan syarat ketat yang sama untuk token
/// Otak AI dan token sesi HUD: berkas biasa saja (symlink, FIFO,
/// perangkat, direktori ditolak), di Unix tanpa mengikuti symlink
/// dan tanpa blokir (O_NOFOLLOW|O_NONBLOCK), tepat satu hardlink,
/// izin tidak lebih terbuka dari 0600. Di Windows tidak ada izin
/// 0600: berkas dibuka dengan FILE_FLAG_OPEN_REPARSE_POINT supaya
/// symlink/junction tidak diikuti, reparse point dan hardlink
/// ditolak pada handle yang terbuka, dan ACL berkas adalah
/// tanggung jawab pemilik (SEMAR tidak memeriksa/mengatur ACL).
/// Isi di atas 4096 byte ditolak tegas, tidak dipotong
/// diam-diam. Pesan galat tidak pernah memantulkan isi token.
fn read_token_file(path: &Path, label: &str) -> Result<String, String> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{label} adalah symlink, ditolak; pakai berkas biasa (di Unix berizin 0600)"
            ));
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(oflags::NOFOLLOW | oflags::NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: buka reparse point-nya
        // sendiri, jangan ikuti ke target, supaya pemeriksaan
        // atribut di bawah menilai berkas yang disebut, dan tukar
        // symlink sesudah cek symlink_metadata tidak lolos.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options
        .open(path)
        .map_err(|e| format!("tidak bisa membaca {label}: {e}"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("tidak bisa memeriksa {label}: {e}"))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(format!(
                "{label} adalah reparse point (symlink/junction), ditolak"
            ));
        }
    }
    if !meta.is_file() {
        return Err(format!(
            "{label} bukan berkas biasa, ditolak (symlink/FIFO/perangkat/direktori tidak diterima)"
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.nlink() != 1 {
            return Err(format!("{label} adalah hardlink, ditolak"));
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{label} langsung jalan {mode:03o}, terlalu terbuka; wajib 0600 (chmod 600 berkas token)"
            ));
        }
    }
    #[cfg(windows)]
    {
        // Hardlink di Windows tidak terlihat dari metadata biasa:
        // periksa jumlah tautan pada handle yang sama yang akan
        // dibaca, dengan pemeriksaan sandbox yang sama.
        semar::sandbox::reject_hardlink(&file)
            .map_err(|cause| token_hardlink_check_error(label, cause))?;
    }
    let mut buf = Vec::new();
    if let Err(e) = Read::by_ref(&mut file)
        .take((MAX_TOKEN_FILE_BYTES + 1) as u64)
        .read_to_end(&mut buf)
    {
        scrub_bytes(&mut buf);
        return Err(format!("tidak bisa membaca {label}: {e}"));
    }
    if buf.len() > MAX_TOKEN_FILE_BYTES {
        scrub_bytes(&mut buf);
        return Err(format!(
            "{label} terlalu besar (lebih dari {MAX_TOKEN_FILE_BYTES} byte), ditolak utuh"
        ));
    }
    let content = match String::from_utf8(buf) {
        Ok(content) => content,
        Err(e) => {
            let mut bytes = e.into_bytes();
            scrub_bytes(&mut bytes);
            return Err(format!("{label} bukan teks UTF-8, ditolak"));
        }
    };
    let token = content.trim().to_string();
    scrub_string(content);
    if token.is_empty() {
        return Err(format!("{label} kosong"));
    }
    Ok(token)
}

/// Urutan sumber token: berkas token menang atas variabel
/// lingkungan. Variabel hanya alternatif bila berkas tidak disebut;
/// berkas yang disebut tetapi tidak sah adalah galat, bukan alasan
/// diam-diam memakai variabel.
fn token_precedence(file_token: Option<String>, env_token: Option<String>) -> Option<String> {
    file_token.or(env_token)
}

fn mandor_config(
    url: &Option<String>,
    token_file: &Option<String>,
) -> Result<Option<MandorConfig>, String> {
    match (url, token_file) {
        (None, Some(_)) => Err("--bridge-token-file butuh --bridge-url".to_string()),
        (None, None) => Ok(None),
        (Some(url), token_file) => {
            let file_token = match token_file {
                Some(path) => Some(read_token_file(Path::new(path), "token Otak AI")?),
                None => None,
            };
            // Berkas menang: variabel lingkungan bahkan tidak dibaca
            // bila berkas token disebut.
            let env_token = if file_token.is_none() {
                // Nama baru menang; nilai kosong dianggap tidak
                // dipasang dan tidak menutupi alias lama yang sah.
                std::env::var("SEMAR_BRIDGE_TOKEN")
                    .ok()
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| {
                        std::env::var("SEMAR_MUSE_TOKEN")
                            .ok()
                            .filter(|value| !value.trim().is_empty())
                    })
                    .or_else(|| {
                        std::env::var("SEMAR_MANDOR_TOKEN")
                            .ok()
                            .filter(|value| !value.trim().is_empty())
                    })
            } else {
                None
            };
            let token = token_precedence(file_token, env_token);
            Ok(Some(MandorConfig::parse(url, token)?))
        }
    }
}

/// Kunci satu instans per sandbox: direktori yang dibuat atomik
/// (`create_dir` hanya berhasil untuk satu proses) berisi berkas
/// `pid` 0600. Di Linux berkas itu juga memuat starttime proses
/// dari /proc supaya pid yang dipakai ulang proses lain tidak
/// dianggap instans lama yang masih hidup. Tanpa unsafe/FFI.
///
/// Kunci yatim (pemilik mati sesudah Ctrl+C/crash, atau pid
/// dipakai ulang) dibersihkan otomatis di Windows/Linux/macOS
/// berdasarkan identitas proses; instans yang benar-benar hidup
/// tetap menolak instans kedua dengan pesan sederhana.
struct InstanceLock {
    dir: PathBuf,
    pid: u32,
    starttime: Option<u64>,
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // Hanya hapus kunci yang terbukti milik sendiri: pid (dan
        // starttime di Linux) pada berkas harus sama persis. Direktori
        // dipindah dulu ke nama unik secara atomik lalu isinya
        // diverifikasi lagi, supaya kunci yang ditukar proses lain
        // di antara pemeriksaan dan penghapusan tidak ikut terhapus;
        // kunci asing yang terpindah dikembalikan.
        let Some(raw) = read_lock_pid_raw(&self.dir) else {
            return;
        };
        let Some((pid, starttime)) = parse_lock_pid(&raw) else {
            return;
        };
        if pid != self.pid || starttime != self.starttime {
            return;
        }
        let trash = self.dir.with_file_name(format!(
            ".semar-instance.lock.drop-{}-{}",
            self.pid,
            semar::sha256::random_hex(8)
        ));
        if std::fs::rename(&self.dir, &trash).is_err() {
            return;
        }
        if read_lock_pid_raw(&trash).as_deref() != Some(raw.as_str()) {
            let _ = std::fs::rename(&trash, &self.dir);
            return;
        }
        let _ = std::fs::remove_file(trash.join("pid"));
        let _ = std::fs::remove_file(trash.join("session-token"));
        let _ = std::fs::remove_dir(&trash);
    }
}

impl InstanceLock {
    /// Token sesi panel disimpan hanya di dalam folder kunci
    /// (0700 di Unix) dan ikut terhapus saat SEMAR berhenti atau
    /// kunci yatim dibersihkan start berikutnya. Tidak ada token
    /// yang tertinggal sesudah SEMAR mati.
    fn write_session_token(&self, token: &str, port: u16) -> Result<(), String> {
        let path = self.dir.join("session-token");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(oflags::NOFOLLOW);
        }
        let mut file = options
            .open(&path)
            .map_err(|e| format!("tidak bisa menulis token sesi: {e}"))?;
        file.write_all(format!("{token}\n{port}\n").as_bytes())
            .and_then(|()| file.flush())
            .map_err(|e| format!("tidak bisa menulis token sesi: {e}"))
    }
}

/// Isi mentah berkas pid kunci, atau None bila kunci/pid bukan
/// direktori/berkas biasa (termasuk symlink: tidak pernah diikuti).
fn read_lock_pid_raw(dir: &Path) -> Option<String> {
    let dir_meta = std::fs::symlink_metadata(dir).ok()?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return None;
    }
    let pid_path = dir.join("pid");
    let pid_meta = std::fs::symlink_metadata(&pid_path).ok()?;
    if pid_meta.file_type().is_symlink() || !pid_meta.is_file() {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(oflags::NOFOLLOW | oflags::NONBLOCK);
    }
    let mut file = options.open(&pid_path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut buf = Vec::new();
    Read::by_ref(&mut file)
        .take(129)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > 128 {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// Urai isi berkas pid: baris pertama pid, di Linux baris kedua
/// wajib starttime. Bentuk lain = kunci belum lengkap/asing.
fn parse_lock_pid(raw: &str) -> Option<(u32, Option<u64>)> {
    let mut lines = raw.lines();
    let pid: u32 = lines.next()?.trim().parse().ok()?;
    if pid == 0 {
        return None;
    }
    let starttime = match lines.next() {
        Some(line) if !line.trim().is_empty() => Some(line.trim().parse::<u64>().ok()?),
        _ => None,
    };
    if lines.any(|line| !line.trim().is_empty()) {
        return None;
    }
    Some((pid, starttime))
}

enum ProcState {
    Dead,
    /// Hidup; Some(waktu-mulai) bila OS memberi identitas proses
    /// yang membedakan pid dipakai ulang (Linux starttime,
    /// Windows creation time).
    Alive(Option<u64>),
    Unknown,
}

/// Keadaan proses dari /proc: mati (tidak ada, zombie, atau sudah
/// lepas), hidup beserta starttime-nya (field 22 /proc/<pid>/stat),
/// atau tidak bisa dipastikan (dianggap hidup oleh pemanggil).
#[cfg(target_os = "linux")]
fn proc_state(pid: u32) -> ProcState {
    let text = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ProcState::Dead,
        Err(_) => return ProcState::Unknown,
    };
    // comm di dalam kurung bisa memuat spasi dan kurung; field
    // sesudah kurung tutup terakhir: state field 3, starttime
    // field 22, jadi starttime adalah token ke-19 sesudah comm.
    let Some(close) = text.rfind(')') else {
        return ProcState::Unknown;
    };
    let mut fields = text[close + 1..].split_whitespace();
    let Some(state) = fields.next() else {
        return ProcState::Unknown;
    };
    if state == "Z" || state == "X" || state == "x" {
        return ProcState::Dead;
    }
    match fields.nth(18).and_then(|s| s.parse::<u64>().ok()) {
        Some(starttime) => ProcState::Alive(Some(starttime)),
        None => ProcState::Unknown,
    }
}

/// Keadaan proses Windows: OpenProcess + GetExitCodeProcess.
/// Pid tidak ada (ERROR_INVALID_PARAMETER) = mati; akses ditolak
/// = proses ada. Waktu pembuatan proses (FILETIME) jadi identitas
/// anti pid-dipakai-ulang, sama peran starttime Linux.
#[cfg(windows)]
fn proc_state(pid: u32) -> ProcState {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
        fn GetExitCodeProcess(process: *mut c_void, exit_code: *mut u32) -> i32;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn GetProcessTimes(
            process: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    // SAFETY: pid bukan nol (parse_lock_pid menolak 0); handle
    // hasil diperiksa null dan selalu ditutup di semua jalur.
    #[allow(unsafe_code)]
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        // SAFETY: membaca kode galat utas ini sesudah OpenProcess gagal.
        #[allow(unsafe_code)]
        let error = unsafe { GetLastError() };
        return match error {
            ERROR_INVALID_PARAMETER => ProcState::Dead,
            ERROR_ACCESS_DENIED => ProcState::Alive(None),
            _ => ProcState::Unknown,
        };
    }
    // Tunggu 0 ms: WAIT_OBJECT_0 berarti proses sudah selesai,
    // apa pun kode keluarnya — termasuk 259 yang sama dengan
    // STILL_ACTIVE dan dulu membuat kunci yatim terlihat hidup.
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    // SAFETY: handle sah dari OpenProcess; timeout 0 tidak menunggu.
    #[allow(unsafe_code)]
    let tunggu = unsafe { WaitForSingleObject(handle, 0) };
    if tunggu == WAIT_OBJECT_0 {
        // SAFETY: menutup handle sah tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle)
        };
        return ProcState::Dead;
    }
    if tunggu != WAIT_TIMEOUT {
        // SAFETY: menutup handle sah tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle)
        };
        return ProcState::Unknown;
    }
    let mut exit_code = 0u32;
    // SAFETY: handle sah dari OpenProcess; penunjuk keluar lokal.
    #[allow(unsafe_code)]
    let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
    if ok == 0 {
        // SAFETY: menutup handle sah tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle)
        };
        return ProcState::Unknown;
    }
    if exit_code != STILL_ACTIVE {
        // SAFETY: menutup handle sah tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle)
        };
        return ProcState::Dead;
    }
    let mut creation = FileTime::default();
    let mut exit = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    // SAFETY: handle sah; keempat penunjuk keluar lokal terpisah.
    #[allow(unsafe_code)]
    let times_ok =
        unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    // SAFETY: menutup handle sah tepat sekali.
    #[allow(unsafe_code)]
    unsafe {
        CloseHandle(handle)
    };
    if times_ok == 0 {
        ProcState::Alive(None)
    } else {
        ProcState::Alive(Some(((creation.high as u64) << 32) | creation.low as u64))
    }
}

/// Keadaan proses macOS/Unix lain: kill(pid, 0) tanpa sinyal.
/// ESRCH = mati, EPERM = ada tapi bukan milik kita.
#[cfg(all(unix, not(target_os = "linux")))]
fn proc_state(pid: u32) -> ProcState {
    extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
        #[cfg(target_os = "macos")]
        fn __error() -> *mut i32;
    }
    if pid > i32::MAX as u32 {
        return ProcState::Dead;
    }
    // SAFETY: sinyal 0 hanya memeriksa keberadaan proses.
    #[allow(unsafe_code)]
    let result = unsafe { kill(pid as i32, 0) };
    if result == 0 {
        return ProcState::Alive(None);
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: __error mengembalikan penunjuk errno utas ini.
        #[allow(unsafe_code)]
        let errno = unsafe { *__error() };
        match errno {
            3 => ProcState::Dead,        // ESRCH
            1 => ProcState::Alive(None), // EPERM
            _ => ProcState::Unknown,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        ProcState::Unknown
    }
}

#[cfg(not(any(target_os = "linux", windows, unix)))]
fn proc_state(_pid: u32) -> ProcState {
    ProcState::Unknown
}

enum ExistingLock {
    /// Kunci yatim: pemiliknya terbukti mati (atau pid dipakai
    /// ulang proses lain, atau kunci belum lengkap yang sudah
    /// lama). Isi pid persis seperti yang dinilai; None untuk
    /// kunci belum lengkap tanpa berkas pid.
    Stale(Option<String>),
}

/// Nilai kunci yang sudah ada. Err = SEMAR lain masih hidup,
/// instans kedua ditolak dengan pesan sederhana. Ok(Stale) bila
/// pemilik kunci terbukti mati di Windows/Linux/macOS, supaya
/// start sesudah Ctrl+C/crash langsung jalan tanpa hapus manual.
fn classify_existing_lock(dir: &Path) -> Result<ExistingLock, String> {
    let meta = std::fs::symlink_metadata(dir)
        .map_err(|e| format!("tidak bisa memeriksa kunci instans {}: {e}", dir.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        // Bukan kunci buatan SEMAR: jangan dihapus diam-diam.
        return Err(format!(
            "Ada berkas asing di tempat kunci SEMAR ({}). Periksa berkas itu, lalu coba lagi.",
            dir.display()
        ));
    }
    let pid_path = dir.join("pid");
    if let Ok(pid_meta) = std::fs::symlink_metadata(&pid_path) {
        if pid_meta.file_type().is_symlink() {
            return Err(
                "Kunci SEMAR terlihat rusak. Tutup SEMAR lain bila ada, lalu coba lagi."
                    .to_string(),
            );
        }
    }
    let Some(raw) = read_lock_pid_raw(dir) else {
        // Kunci belum lengkap: instans lain mungkin sedang mulai.
        // Bila sudah lebih dari 10 detik, itu sisa crash saat
        // mulai dan aman dibersihkan.
        let old_enough = meta
            .modified()
            .ok()
            .and_then(|mtime| mtime.elapsed().ok())
            .map(|age| age.as_secs() >= 10)
            .unwrap_or(false);
        if old_enough {
            return Ok(ExistingLock::Stale(None));
        }
        return Err("SEMAR lain sedang mulai. Tunggu sebentar, lalu coba lagi.".to_string());
    };
    let Some((pid, starttime)) = parse_lock_pid(&raw) else {
        let old_enough = meta
            .modified()
            .ok()
            .and_then(|mtime| mtime.elapsed().ok())
            .map(|age| age.as_secs() >= 10)
            .unwrap_or(false);
        if old_enough {
            return Ok(ExistingLock::Stale(Some(raw)));
        }
        return Err("SEMAR lain sedang mulai. Tunggu sebentar, lalu coba lagi.".to_string());
    };
    match proc_state(pid) {
        ProcState::Dead => Ok(ExistingLock::Stale(Some(raw))),
        ProcState::Alive(current) => {
            // Identitas proses (starttime Linux / creation time
            // Windows) beda = pid dipakai ulang, kunci yatim.
            if let (Some(recorded), Some(current)) = (starttime, current) {
                if recorded != current {
                    return Ok(ExistingLock::Stale(Some(raw)));
                }
            }
            Err(
                "SEMAR sudah berjalan, Bos. Panelnya yang sudah terbuka dipakai saja; tutup SEMAR lama dulu bila mau mulai ulang."
                    .to_string(),
            )
        }
        ProcState::Unknown => Err(
            "SEMAR sepertinya sudah berjalan, Bos. Pakai panel yang sudah terbuka, atau tutup SEMAR lama dulu."
                .to_string(),
        ),
    }
}

/// Buang kunci yatim dengan memindahkannya dulu ke nama unik
/// secara atomik (rename): hanya satu penantang yang berhasil
/// memindah, dan isi pid hasil pindahan diverifikasi sama persis
/// dengan yang dinilai yatim. Token sesi ikut terhapus.
fn remove_stale_lock(dir: &Path, judged_raw: &Option<String>) -> Result<(), String> {
    let trash = dir.with_file_name(format!(
        ".semar-instance.lock.stale-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    match std::fs::rename(dir, &trash) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(format!(
                "Tidak bisa membersihkan kunci SEMAR lama: {e}. Tutup SEMAR lain bila ada, lalu coba lagi."
            ))
        }
    }
    let moved_raw = read_lock_pid_raw(&trash);
    if &moved_raw != judged_raw {
        // Yang terpindah bukan kunci yatim yang dinilai: kembalikan.
        return match std::fs::rename(&trash, dir) {
            Ok(()) => Err("SEMAR sudah berjalan, Bos. Pakai panel yang sudah terbuka.".to_string()),
            Err(_) => Err(
                "Kunci SEMAR berubah di tengah jalan. Tutup semua SEMAR, lalu coba lagi."
                    .to_string(),
            ),
        };
    }
    let _ = std::fs::remove_file(trash.join("pid"));
    let _ = std::fs::remove_file(trash.join("session-token"));
    let _ = std::fs::remove_dir(&trash);
    Ok(())
}

fn acquire_instance_lock(sandbox_root: &Path) -> Result<InstanceLock, String> {
    let dir = sandbox_root.join(".semar-instance.lock");
    let pid = std::process::id();
    // Retry terbatas hanya untuk membuang kunci basi Linux dan
    // balapan sesudahnya; selebihnya fail-closed.
    for _attempt in 0..4 {
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                let cleanup = |dir: &Path| {
                    let _ = std::fs::remove_file(dir.join("pid"));
                    let _ = std::fs::remove_dir(dir);
                };
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Err(e) =
                        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                    {
                        cleanup(&dir);
                        return Err(format!("tidak bisa mengamankan kunci instans: {e}"));
                    }
                }
                // Identitas proses sendiri: starttime Linux atau
                // creation time Windows, supaya kunci yatim bisa
                // dibedakan dari pid yang dipakai ulang.
                #[cfg(any(target_os = "linux", windows))]
                let starttime = match proc_state(pid) {
                    ProcState::Alive(starttime) => starttime,
                    _ => None,
                };
                #[cfg(not(any(target_os = "linux", windows)))]
                let starttime: Option<u64> = None;
                let content = match starttime {
                    Some(starttime) => format!("{pid}\n{starttime}\n"),
                    None => format!("{pid}\n"),
                };
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600).custom_flags(oflags::NOFOLLOW);
                }
                let written = options.open(dir.join("pid")).and_then(|mut file| {
                    file.write_all(content.as_bytes())?;
                    file.flush()
                });
                if let Err(e) = written {
                    cleanup(&dir);
                    return Err(format!("tidak bisa menulis pid kunci instans: {e}"));
                }
                return Ok(InstanceLock {
                    dir,
                    pid,
                    starttime,
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                match classify_existing_lock(&dir)? {
                    ExistingLock::Stale(raw) => remove_stale_lock(&dir, &raw)?,
                }
            }
            Err(e) => {
                return Err(format!(
                    "tidak bisa membuat kunci instans {}: {e}",
                    dir.display()
                ))
            }
        }
    }
    Err("SEMAR sudah berjalan, Bos. Pakai panel yang sudah terbuka.".to_string())
}

/// Folder rumah pengguna (sandbox bawaan ada di sini).
fn home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.is_empty() {
                return PathBuf::from(profile);
            }
        }
    }
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn default_sandbox_dir() -> PathBuf {
    home_dir().join("semar-sandbox")
}

/// Berkas pengalih panel: token sesi TIDAK pernah masuk
/// argumen proses pembuka browser (terlihat di daftar proses
/// pengguna lain). Yang dibuka browser adalah berkas HTML
/// sementara berizin 0600 (ACL pengguna di Windows) berisi
/// pengalihan ke URL panel; berkas lama dibersihkan berkala
/// dan berkas ini dihapus sendiri sesudah 30 detik bila
/// proses SEMAR masih hidup.
fn write_panel_redirect(url: &str) -> Option<PathBuf> {
    // Hanya URL panel loopback kita yang boleh dialihkan.
    if !url.starts_with("http://127.0.0.1:") || !url.contains("/#token=") {
        return None;
    }
    let dir = std::env::temp_dir();
    // Sapu pengalih lama (>60 detik) dari klik sebelumnya.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("semar-panel-") && name.ends_with(".html") {
                if let Ok(meta) = entry.metadata() {
                    if meta
                        .modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age.as_secs() > 60)
                    {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
    let path = dir.join(format!(
        "semar-panel-{}-{}.html",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>SEMAR</title>\
         <script>location.replace({url:?});</script>\
         <noscript><a href=\"{url}\">Buka panel SEMAR</a></noscript>"
    );
    // Urutan wajib: berkas dibuat KOSONG, ACL Windows
    // dikunci ke pengguna saat ini, BARU isi bertoken ditulis.
    // Menulis token dulu lalu mengunci ACL membuka jendela
    // berkas bertoken terbaca pengguna lain di folder temp
    // bersama. ACL gagal = berkas kosong dihapus, token tidak
    // pernah menyentuh disk tanpa perlindungan.
    let mut file = match options.open(&path) {
        Ok(file) => file,
        Err(_) => return None,
    };
    #[cfg(windows)]
    if !restrict_redirect_acl(&path) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let written = file.write_all(html.as_bytes()).and_then(|()| file.flush());
    drop(file);
    if written.is_err() {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let cleanup = path.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let _ = std::fs::remove_file(cleanup);
    });
    Some(path)
}

/// Prinsipal ACL Windows untuk pengguna saat ini:
/// `USERDOMAIN\USERNAME` bila domain ada, selain itu
/// `USERNAME` saja. Nama kosong atau memuat karakter yang
/// bisa mengubah spesifikasi grant icacls (`:`, `/`, `\`,
/// kurung, kutip, pemisah) ditolak — prinsipal karangan dari
/// variabel lingkungan tidak boleh menyuntikkan grant lain.
#[cfg(any(windows, test))]
fn windows_acl_principal(domain: Option<&str>, user: Option<&str>) -> Option<String> {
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
    let user = clean(user?)?;
    match domain {
        // Domain disebut tetapi rusak: fail-closed, jangan
        // diam-diam turun ke prinsipal lokal yang bisa jadi
        // akun berbeda.
        Some(domain) if !domain.trim().is_empty() => {
            clean(domain).map(|domain| format!("{domain}\\{user}"))
        }
        _ => Some(user),
    }
}

/// Kunci ACL berkas pengalih ke pengguna saat ini saja
/// (warisan dimatikan). True hanya bila icacls benar-benar
/// berhasil; pemanggil tidak menulis isi bertoken sebelum
/// ini true.
#[cfg(windows)]
fn restrict_redirect_acl(path: &Path) -> bool {
    let Some(principal) = windows_acl_principal(
        std::env::var("USERDOMAIN").ok().as_deref(),
        std::env::var("USERNAME").ok().as_deref(),
    ) else {
        return false;
    };
    let icacls = semar::desktop_state::windows_system_program(
        std::env::var("SystemRoot").ok().as_deref(),
        "icacls.exe",
    )
    .unwrap_or_else(|| "C:\\Windows\\System32\\icacls.exe".to_string());
    std::process::Command::new(icacls)
        .arg(path)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("{principal}:(F)"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Buka tautan panel di browser bawaan lewat berkas pengalih
/// 0600, bukan URL bertoken sebagai argumen. Kegagalan tidak
/// fatal: tautannya tetap dicetak untuk dibuka manual.
fn open_browser(url: &str) -> bool {
    let Some(redirect) = write_panel_redirect(url) else {
        return false;
    };
    let target = redirect.to_string_lossy().into_owned();
    #[cfg(windows)]
    let (program, args): (String, Vec<String>) = (
        semar::desktop_state::windows_system_program(
            std::env::var("SystemRoot").ok().as_deref(),
            "explorer.exe",
        )
        .unwrap_or_else(|| "C:\\Windows\\explorer.exe".to_string()),
        vec![target],
    );
    #[cfg(target_os = "macos")]
    let (program, args): (String, Vec<String>) = ("/usr/bin/open".to_string(), vec![target]);
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let (program, args): (String, Vec<String>) = (
        if Path::new("/usr/bin/xdg-open").exists() {
            "/usr/bin/xdg-open".to_string()
        } else {
            "xdg-open".to_string()
        },
        vec![target],
    );
    let mut command = std::process::Command::new(program);
    command
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

/// Baris alamat panel untuk terminal. URL SELALU ikut dicetak,
/// juga sesudah browser dibuka otomatis: spawn browser yang
/// berhasil belum berarti jendelanya benar-benar tampil, jadi
/// alamat ini cadangan Bos untuk dibuka manual.
fn panel_url_lines(url: &str, opened: bool) -> Vec<String> {
    if opened {
        vec![
            "Panel dibuka di browser bawaan.".to_string(),
            "Kalau browser tidak tampil, buka alamat ini manual:".to_string(),
            format!("  {url}"),
        ]
    } else {
        vec!["Buka panel ini di browser:".to_string(), format!("  {url}")]
    }
}

fn print_panel_url(url: &str, opened: bool) {
    for line in panel_url_lines(url, opened) {
        println!("{line}");
    }
}

/// Gabungkan aplikasi umum yang terpasang di mesin ini (penemuan
/// yang sama persis dengan serve lewat Engine::new) ke daftar
/// check/routing, supaya "buka chrome/notepad/microsoft" tidak
/// KLARIFIKASI palsu hanya karena --allow-app tidak diketik.
/// Daftar manual operator tetap menang.
fn merge_discovered_common_apps(apps: &mut BTreeMap<String, AllowApp>) {
    for (name, (path, args)) in semar::apps::discover_common_apps() {
        apps.entry(name).or_insert(AllowApp { path, args });
    }
}

/// Baca berkas `session-token` di folder kunci dengan batas
/// keras: berkas biasa saja (symlink/FIFO/perangkat ditolak),
/// di Unix dibuka NOFOLLOW|NONBLOCK supaya symlink yang
/// ditukar sesudah pemeriksaan tidak diikuti dan FIFO tidak
/// pernah memblokir pembaca, maksimum 256 byte (token +
/// port jauh di bawah itu; lebih besar = bukan berkas kita).
/// Di Windows reparse point tidak diikuti, sama seperti
/// berkas token lain.
fn read_session_token(lock_dir: &Path) -> Option<String> {
    const MAX_SESSION_TOKEN_BYTES: usize = 256;
    let path = lock_dir.join("session-token");
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(oflags::NOFOLLOW | oflags::NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(&path).ok()?;
    let file_meta = file.metadata().ok()?;
    if !file_meta.is_file() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if file_meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
    }
    let mut buf = Vec::new();
    Read::by_ref(&mut file)
        .take((MAX_SESSION_TOKEN_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > MAX_SESSION_TOKEN_BYTES {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// URL panel instans SEMAR yang sedang hidup (dari token sesi di
/// folder kunci), untuk klik dua kali kedua: panel yang sudah
/// berjalan dibuka lagi, bukan galat.
fn existing_panel_url(sandbox_root: &Path) -> Option<String> {
    let dir = sandbox_root.join(".semar-instance.lock");
    let raw = read_lock_pid_raw(&dir)?;
    let (pid, starttime) = parse_lock_pid(&raw)?;
    match proc_state(pid) {
        ProcState::Alive(current) => {
            if let (Some(recorded), Some(current)) = (starttime, current) {
                if recorded != current {
                    return None;
                }
            }
        }
        _ => return None,
    }
    let text = read_session_token(&dir)?;
    let mut lines = text.lines();
    let token = lines.next()?.trim();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    if token.len() < 16 || !token.chars().all(|c| c.is_ascii_alphanumeric()) || port == 0 {
        return None;
    }
    Some(format!("http://127.0.0.1:{port}/#token={token}"))
}

static STOP_FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_stop_signal(_signal: i32) {
    STOP_FLAG.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(windows)]
extern "system" fn handle_console_ctrl(_ctrl_type: u32) -> i32 {
    STOP_FLAG.store(true, std::sync::atomic::Ordering::SeqCst);
    1
}

/// Pasang penangan Ctrl+C (dan SIGTERM di Unix) supaya SEMAR
/// berhenti bersih: kunci instans + token sesi terhapus dan
/// start berikutnya langsung jalan.
fn install_stop_handler() -> Arc<std::sync::atomic::AtomicBool> {
    #[cfg(unix)]
    {
        extern "C" {
            fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
        }
        // SAFETY: handler hanya menyalakan AtomicBool.
        #[allow(unsafe_code)]
        unsafe {
            signal(2, handle_stop_signal); // SIGINT
            signal(15, handle_stop_signal); // SIGTERM
        }
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
        }
        // SAFETY: handler hanya menyalakan AtomicBool.
        #[allow(unsafe_code)]
        unsafe {
            SetConsoleCtrlHandler(handle_console_ctrl, 1);
        }
    }
    // Bendera bersama: thread penyalin dari statis sinyal.
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let copy = Arc::clone(&flag);
    std::thread::spawn(move || loop {
        if STOP_FLAG.load(std::sync::atomic::Ordering::SeqCst) {
            copy.store(true, std::sync::atomic::Ordering::SeqCst);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    });
    flag
}

fn cmd_serve(args: &[String]) -> Result<(), String> {
    // Penangan Ctrl+C dipasang PERTAMA, sebelum kunci instans,
    // token sesi, sidecar, dan pembukaan browser: SIGINT yang
    // tiba di jendela penyiapan itu dulu membunuh proses dengan
    // aksi bawaan (status bukan sukses, kunci+token tertinggal)
    // karena handler baru dipasang tepat sebelum serve_until,
    // padahal token sesi sudah terlihat pengamat luar (cacat
    // loop putaran 39). Bendera yang menyala selama penyiapan
    // membuat serve_until langsung berhenti dan Drop kunci
    // membersihkan seperti Ctrl+C biasa.
    let stop = install_stop_handler();
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut mandor_url: Option<String> = None;
    let mut mandor_token_file: Option<String> = None;
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut catalog = CatalogFlags::default();
    let mut mcp_allow: Vec<String> = Vec::new();
    let mut a2a_allow: Vec<String> = Vec::new();
    let mut mcp_budget: Option<u64> = None;
    let mut a2a_budget: Option<u64> = None;
    let mut open_panel = false;
    let mut i = 0;
    while i < args.len() {
        if consume_catalog_flag(args, &mut i, &mut catalog)? {
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--open" => open_panel = true,
            "--no-open" => open_panel = false,
            "--sandbox" => {
                if sandbox_dir.is_some() {
                    return Err("--sandbox dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--sandbox butuh folder")?;
                if value.starts_with("--") {
                    return Err(format!("--sandbox butuh folder, bukan flag: {value}"));
                }
                sandbox_dir = Some(PathBuf::from(value));
            }
            "--allow-app" => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--bridge-url" | "--muse-url" | "--mandor-url" => {
                if mandor_url.is_some() {
                    return Err("--bridge-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--bridge-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--bridge-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--bridge-token-file" | "--muse-token-file" | "--mandor-token-file" => {
                if mandor_token_file.is_some() {
                    return Err("--bridge-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--bridge-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--bridge-token-file butuh path, bukan flag: {value}"
                    ));
                }
                mandor_token_file = Some(value.clone());
            }
            "--mcp-allow" | "--a2a-allow" => {
                let flag = args[i].clone();
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--mcp-allow/--a2a-allow butuh daftar nama")?;
                if value.starts_with("--") {
                    return Err(format!("{flag} butuh daftar nama, bukan flag: {value}"));
                }
                if flag == "--mcp-allow" {
                    mcp_allow.push(value.clone());
                } else {
                    a2a_allow.push(value.clone());
                }
            }
            "--mcp-budget" | "--a2a-budget" => {
                let flag = args[i].clone();
                i += 1;
                let value = args.get(i).ok_or("--mcp-budget/--a2a-budget butuh angka")?;
                let budget: u64 = value
                    .parse()
                    .map_err(|_| format!("{flag} harus angka: {value}"))?;
                let slot = if flag == "--mcp-budget" {
                    &mut mcp_budget
                } else {
                    &mut a2a_budget
                };
                if slot.is_some() {
                    return Err(format!("{flag} dobel"));
                }
                *slot = Some(budget);
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        i += 1;
    }
    // Allowlist MCP/A2A pemilik: flag dan env digabung (union),
    // budget flag menang atas env. Nilai env tidak pernah
    // ditampilkan; yang dicetak hanya hitungannya.
    if let Ok(value) = std::env::var("SEMAR_MCP_ALLOW") {
        if !value.trim().is_empty() {
            mcp_allow.push(value);
        }
    }
    if let Ok(value) = std::env::var("SEMAR_A2A_ALLOW") {
        if !value.trim().is_empty() {
            a2a_allow.push(value);
        }
    }
    let env_budget = |name: &str| -> Result<Option<u64>, String> {
        match std::env::var(name) {
            Ok(value) if !value.trim().is_empty() => value
                .trim()
                .parse::<u64>()
                .map(Some)
                .map_err(|_| format!("{name} harus angka")),
            _ => Ok(None),
        }
    };
    if mcp_budget.is_none() {
        mcp_budget = env_budget("SEMAR_MCP_BUDGET")?;
    }
    if a2a_budget.is_none() {
        a2a_budget = env_budget("SEMAR_A2A_BUDGET")?;
    }
    // Tanpa --sandbox: sandbox bawaan di folder rumah pengguna,
    // jadi klik dua kali semar.exe langsung jalan.
    let sandbox_dir = sandbox_dir.unwrap_or_else(default_sandbox_dir);
    let mandor = mandor_config(&mandor_url, &mandor_token_file)?;
    let sandbox = Sandbox::open(&sandbox_dir)?;
    // Klik dua kali saat SEMAR sudah hidup: buka panel instans
    // yang berjalan, bukan galat.
    if open_panel {
        if let Some(url) = existing_panel_url(sandbox.root()) {
            println!("SEMAR sudah berjalan, Bos. Panelnya dibuka lagi.");
            let opened = open_browser(&url);
            print_panel_url(&url, opened);
            return Ok(());
        }
    }
    // Satu sandbox satu instans. Kunci yatim pemilik mati
    // dibersihkan otomatis; kunci dipegang sampai serve selesai
    // dan Drop menghapus kunci + token sesi milik sendiri.
    let instance_lock = acquire_instance_lock(sandbox.root())?;
    let engine = Arc::new(Engine::new(sandbox, apps, Box::new(SystemLauncher))?);
    catalog.apply(&engine)?;
    let mcp_summary = engine.configure_mcp_a2a(&mcp_allow, &a2a_allow, mcp_budget, a2a_budget)?;
    // Otak AI tertanam selalu tersedia untuk panel; bridge lama
    // (--bridge-url) tetap menang bila Bos memberikannya.
    let otak_store = Arc::new(OtakStore::new(OtakStore::default_path()));
    let server = match mandor {
        Some(config) => {
            let planner = Arc::new(HttpPlanner::new(config));
            let label = format!("bridge lama {}", planner.endpoint_label());
            Server::bind_full(
                engine,
                Some(planner as Arc<dyn Planner + Send + Sync>),
                Some(label),
                Some(otak_store.clone()),
                true,
            )
        }
        None => Server::bind_with_otak(engine, otak_store.clone()),
    }
    .map_err(|e| {
        format!("Panel SEMAR tidak bisa dimulai: {e}. Tutup SEMAR lain bila ada, lalu coba lagi.")
    })?;
    // Token sesi disimpan di folder kunci supaya klik ulang bisa
    // membuka panel ini; ikut terhapus saat SEMAR berhenti.
    let _ = instance_lock.write_session_token(server.token(), server.port());
    // Sidecar llama-server otomatis: bila folder runtime di
    // sebelah semar(.exe) berisi llama-server + model .gguf,
    // nyalakan di 127.0.0.1 dan pakai sebagai guru lokal
    // sesi ini (hanya bila Bos belum memasang penyedia lain;
    // konfigurasi tersimpan tidak ditimpa). Sidecar dipegang
    // sampai selesai; Drop mematikannya bersih.
    let (sidecar, pesan_sidecar) = semar::sidecar::mulai_otomatis();
    println!("{pesan_sidecar}");
    if let Some(sidecar_hidup) = sidecar.as_ref() {
        if otak_store.config().is_none() {
            // Kustom loopback wajib kunci di validasi; server
            // lokal tidak memeriksanya, jadi isi penanda.
            if let Ok(config) = OtakConfig::new_with_base_url(
                Provider::KustomOpenAi,
                Some(&semar::sidecar::nama_model(&sidecar_hidup.model)),
                "semar-lokal",
                Some(&sidecar_hidup.base_url()),
            ) {
                otak_store.pasang_sementara(config);
            }
        }
    }
    match server.mandor_label() {
        Some(label) => println!("Otak: {label}"),
        None if otak_store.config().is_none() => println!(
            "Upgrade kepintaran (opsional) belum dipasang; otak lokal tetap bekerja. Di panel, pilih penyedia (NVIDIA/Gemini/OpenAI/Claude/OpenRouter/Groq/Cerebras/Together/DeepSeek/Mistral/xAI/Cloudflare/Lokal (Ollama)/kustom), tempel API key sekali, tes, simpan."
        ),
        None => {}
    }
    println!("{mcp_summary}");
    let url = server.hud_url();
    print_panel_url(&url, open_panel && open_browser(&url));
    // Tray native + hotkey global Windows (Ctrl+Alt+S membuka
    // panel) di thread terpisah. Gagal jujur dan tidak
    // menghentikan SEMAR: panel tetap bisa dibuka manual.
    #[cfg(windows)]
    let _tray = {
        let url_tray = url.clone();
        match semar::win_tray::mulai_tray(std::sync::Arc::new(move || {
            let _ = open_browser(&url_tray);
        })) {
            Ok(tray) => {
                if tray.hotkey_ok {
                    println!(
                        "Tray SEMAR aktif, Bos. Klik ikon tray atau tekan {} untuk membuka panel.",
                        semar::win_tray::HOTKEY_LABEL
                    );
                } else {
                    println!(
                        "Tray SEMAR aktif, Bos. Hotkey {} sudah dipakai aplikasi lain, jadi klik ikon tray untuk membuka panel.",
                        semar::win_tray::HOTKEY_LABEL
                    );
                }
                Some(tray)
            }
            Err(alasan) => {
                eprintln!(
                    "Tray SEMAR tidak aktif ({alasan}); SEMAR tetap jalan, panel dibuka manual dari alamat di atas."
                );
                None
            }
        }
    };
    println!("Tekan Ctrl+C untuk berhenti.");
    // Baris kesiapan dicetak paling akhir sesudah semua pesan
    // startup: pembaca yang berhenti di baris ini (tes kunci
    // instans, pengawas proses) tidak menutup pipa sebelum
    // pesan lain tercetak dan membunuh SEMAR lewat panik
    // println pipa-tertutup di tengah startup.
    println!("SEMAR berjalan, Bos.");
    server.serve_until(stop);
    drop(sidecar);
    drop(instance_lock);
    println!("SEMAR berhenti. Sampai jumpa, Bos.");
    Ok(())
}

/// Pencatat untuk demo: membuktikan aplikasi/URL dibuka tanpa
/// benar-benar meluncurkan apa pun di mesin ini.
#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: std::sync::Arc<Mutex<Vec<String>>>,
}

fn recording_calls(launcher: &RecordingLauncher) -> Vec<String> {
    launcher
        .calls
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("url {url}"));
        Ok(())
    }
}

/// Desktop demo: tidak memanggil alat eksternal apa pun
/// (xdotool/pactl/tangkapan layar masing-masing bisa menunggu
/// sampai batas alat bantu di mesin terbebani, dan demo pernah
/// melewati 30 detik karenanya). Demo membuktikan klasifikasi
/// dan mesin, bukan backend desktop mesin ini.
struct DemoDesktop;

impl semar::desktop::Desktop for DemoDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn pointer_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: semar::desktop::MouseButton,
        _count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: semar::desktop::VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: semar::desktop::SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<semar::desktop_state::WindowSnapshot>, String> {
        Ok(Vec::new())
    }
    fn elements(&self) -> Result<Vec<semar::desktop_state::ElementSnapshot>, String> {
        Ok(Vec::new())
    }
}

/// Tujuan bahasa bebas -> rencana Otak AI -> langsung dijalankan
/// tanpa izin, termasuk tiap langkah berisiko.
fn cmd_mandor(args: &[String]) -> Result<(), String> {
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut mandor_url: Option<String> = None;
    let mut mandor_token_file: Option<String> = None;
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut catalog = CatalogFlags::default();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if words.is_empty() && consume_catalog_flag(args, &mut i, &mut catalog)? {
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--sandbox" if words.is_empty() => {
                if sandbox_dir.is_some() {
                    return Err("--sandbox dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--sandbox butuh folder")?;
                if value.starts_with("--") {
                    return Err(format!("--sandbox butuh folder, bukan flag: {value}"));
                }
                sandbox_dir = Some(PathBuf::from(value));
            }
            "--allow-app" if words.is_empty() => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--bridge-url" | "--muse-url" | "--mandor-url" if words.is_empty() => {
                if mandor_url.is_some() {
                    return Err("--bridge-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--bridge-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--bridge-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--bridge-token-file" | "--muse-token-file" | "--mandor-token-file"
                if words.is_empty() =>
            {
                if mandor_token_file.is_some() {
                    return Err("--bridge-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--bridge-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--bridge-token-file butuh path, bukan flag: {value}"
                    ));
                }
                mandor_token_file = Some(value.clone());
            }
            "--" => {
                words.extend_from_slice(&args[i + 1..]);
                break;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    let sandbox_dir = sandbox_dir.unwrap_or_else(default_sandbox_dir);
    let config = mandor_config(&mandor_url, &mandor_token_file)?;
    if words.is_empty() {
        return Err(
            "otak butuh tujuan, contoh: semar otak --sandbox DIR siapkan catatan rapat".to_string(),
        );
    }
    let goal = words.join(" ");
    let sandbox = Sandbox::open(&sandbox_dir)?;
    let engine = Engine::new(sandbox, apps, Box::new(SystemLauncher))?;
    catalog.apply(&engine)?;
    // Guru siap ditentukan SEBELUM handle_command supaya
    // gerbang routing ambigu (bank contoh keyakinan rendah,
    // termasuk segmen majemuk) tahu planner tersedia dan
    // tidak mengeksekusi tebakan lokal. Sidecar hanya
    // dideteksi (belum dinyalakan) di titik ini.
    let otak_store = Arc::new(OtakStore::new(OtakStore::default_path()));
    let sidecar_siap = matches!(
        semar::sidecar::deteksi_dari(&semar::sidecar::folder_exe(), &|k| {
            std::env::var(k).ok()
        }),
        semar::sidecar::Deteksi::Siap { .. }
    );
    let guru_siap_awal = config.is_some() || otak_store.status().has_key || sidecar_siap;
    engine.set_planner_tersedia(guru_siap_awal);
    // Otak lokal dulu, sesuai bantuan CLI: perintah persis,
    // fuzzy, majemuk, follow-up, dan bahasa bebas yang bisa
    // ditafsir lokal selesai tanpa guru. Guru hanya bila lokal
    // buntu DAN kunci/bridge benar-benar terpasang.
    let outcome = engine.handle_command(&goal);
    let lokal_buntu = outcome.miss.as_ref().is_some_and(|miss| miss.offer_bridge);
    if !lokal_buntu {
        println!("{}", outcome.message);
        if let Some(sumber) = &outcome.sumber {
            println!("Sumber: {sumber}.");
        }
        return Ok(());
    }
    // Sidecar llama-server otomatis: bila folder runtime di
    // sebelah semar(.exe) berisi llama-server + model .gguf,
    // nyalakan di 127.0.0.1 dan pakai sebagai guru lokal
    // sesi ini (hanya bila Bos belum memasang penyedia lain;
    // konfigurasi tersimpan tidak ditimpa). Sidecar dipegang
    // sampai selesai; Drop mematikannya bersih.
    let (sidecar, pesan_sidecar) = semar::sidecar::mulai_otomatis();
    println!("{pesan_sidecar}");
    if let Some(sidecar_hidup) = sidecar.as_ref() {
        if otak_store.config().is_none() {
            // Kustom loopback wajib kunci di validasi; server
            // lokal tidak memeriksanya, jadi isi penanda.
            if let Ok(config) = OtakConfig::new_with_base_url(
                Provider::KustomOpenAi,
                Some(&semar::sidecar::nama_model(&sidecar_hidup.model)),
                "semar-lokal",
                Some(&sidecar_hidup.base_url()),
            ) {
                otak_store.pasang_sementara(config);
            }
        }
    }
    let guru_siap = config.is_some() || otak_store.status().has_key;
    if !guru_siap {
        // Buntu lokal tanpa guru: jawaban jujur lokal, bukan
        // galat menyuruh memasang kunci.
        if semar::pengetahuan::tampak_pertanyaan(&goal) {
            println!("{}", semar::otak_lokal::jawaban_belum_tahu(&goal));
        } else {
            println!("{}", semar::otak_lokal::jawaban_buntu(&goal));
        }
        println!("Sumber: lokal.");
        return Ok(());
    }
    // Bridge lama bila diberikan; selain itu upgrade kepintaran
    // tertanam dari API key panel.
    let planner: Box<dyn Planner> = match config {
        Some(config) => Box::new(HttpPlanner::new(config)),
        None => Box::new(
            semar::otak::OtakPlanner::new(otak_store)
                .dengan_bendera_abort(engine.bendera_berhenti()),
        ),
    };
    let planner = planner.as_ref();
    let fetched = fetch_plan_routed(&engine, planner, &goal)?;
    let plan = fetched.plan;
    let validated = fetched.validated;
    println!("{}", plan_display(&plan, &validated));
    println!(
        "Tingkat model: {} (routing {}); payload {} byte; {}.",
        fetched.tier.label(),
        fetched.decision.reason,
        fetched.payload_bytes,
        engine.token_usage().display()
    );
    println!("Rencana langsung dijalankan tanpa izin.");
    let hook = MandorReplanHook::new(
        planner,
        engine.app_names(),
        &engine,
        fetched.tier,
        fetched.epoch,
    )
    .with_session(
        Some(fetched.hash_konteks.clone()),
        Some(fetched.ack_sesi.clone()),
    );
    let commands: Vec<String> = validated.iter().map(|v| v.command.clone()).collect();
    let envelope = {
        let actions: Vec<_> = commands
            .iter()
            .filter_map(|c| parse_command(c, &engine.app_names()).ok())
            .collect();
        semar::engine::PlanEnvelope::from_plan(&commands, &actions)
    };
    let report = execute_plan_replan(
        &engine,
        &plan,
        semar::engine::LoopCarry {
            envelope: Some(envelope),
            goal: Some(goal.clone()),
            tier: Some(fetched.tier),
            privacy_epoch: Some(fetched.epoch),
            hash_konteks: Some(fetched.hash_konteks.clone()),
            ack_sesi: Some(fetched.ack_sesi.clone()),
            ..semar::engine::LoopCarry::default()
        },
        Some(&fetched.task_id),
        Some(&goal),
        Some(&hook),
    )?;
    println!("{}", report.display());
    {
        // Pilar 1: distilasi hanya sukses penuh tanpa
        // replan/undo, sama seperti panel.
        let langkah_aktual: Vec<String> = report
            .steps
            .iter()
            .filter(|s| s.verification == "terverifikasi")
            .map(|s| s.command.clone())
            .collect();
        if !langkah_aktual.is_empty() {
            engine.distilasi_guru_bukti(
                &goal,
                &langkah_aktual,
                &semar::pilar::BuktiSukses {
                    total_langkah: report.step_total,
                    langkah_terverifikasi: langkah_aktual.len(),
                    berhenti: report.halted_reason.is_some(),
                    replans: report.replans,
                    undo_dilakukan: false,
                },
            );
        }
    }
    Ok(())
}

fn cmd_demo() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "semar-demo-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    let result = run_demo(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn run_demo(dir: &Path) -> Result<(), String> {
    let sandbox = Sandbox::open(dir)?;
    // Aplikasi contoh = berkas kecil di sandbox demo. Launcher
    // pencatat tidak pernah meluncurkannya. Dulu contoh menunjuk
    // biner SEMAR sendiri; pin identitas meng-hash seluruh biner
    // (±93 MB di debug) sehingga demo melewati 30 detik di mesin
    // terbebani (cacat Michael putaran 33).
    let contoh = dir.join("contoh-app.bin");
    std::fs::write(&contoh, b"aplikasi contoh demo SEMAR\n")
        .map_err(|e| format!("tidak bisa membuat aplikasi contoh demo: {e}"))?;
    let contoh = std::fs::canonicalize(&contoh)
        .map_err(|e| format!("tidak bisa menentukan path aplikasi contoh demo: {e}"))?;
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: contoh,
            args: Vec::new(),
        },
    );
    let launcher = RecordingLauncher::default();
    let engine = Engine::with_desktop_discover(
        sandbox,
        apps,
        Box::new(launcher.clone()),
        Box::new(DemoDesktop),
        false,
    )?;

    let check = |label: &str, ok: bool| -> Result<(), String> {
        println!("[{}] {label}", if ok { "OK" } else { "GAGAL" });
        if ok {
            Ok(())
        } else {
            Err(format!("demo gagal: {label}"))
        }
    };

    println!("Demo SEMAR (sandbox sementara: {})", dir.display());

    let out = engine.handle_command("status");
    println!("> status\n{}", out.message);
    check(
        "status langsung jalan tanpa izin",
        out.classification == "SEPELE",
    )?;

    let out = engine.handle_command("notifikasi halo dari SEMAR");
    println!("> notifikasi halo dari SEMAR\n{}", out.message);
    check(
        "notifikasi langsung jalan tanpa izin",
        out.classification == "SEPELE",
    )?;

    // Klasifikasi saja, tanpa resolusi DNS: demo tidak boleh bergantung
    // pada jaringan mesin ini. Pemeriksaan tujuan URL yang sebenarnya
    // terjadi saat perintah dijalankan, bukan saat diklasifikasikan.
    let names: BTreeSet<String> = ["contoh".to_string()].into_iter().collect();
    let (classification, _) = classify_command("buka https://example.com/", &names);
    println!("> buka https://example.com/\nKlasifikasi: {classification:?}");
    check(
        "buka URL berlabel berisiko (langsung jalan bila diperintah)",
        classification == Classification::Risky && recording_calls(&launcher).is_empty(),
    )?;

    let out = engine.handle_command("buat file catatan.txt halo dunia");
    println!("> buat file catatan.txt halo dunia\n{}", out.message);
    check(
        "buat file berisiko langsung jalan tanpa izin",
        out.classification == "BERISIKO" && dir.join("catatan.txt").exists(),
    )?;

    let out = engine.handle_command("baca catatan.txt");
    println!("> baca catatan.txt\n{}", out.message);
    check(
        "baca sandbox langsung jalan",
        out.message.contains("halo dunia"),
    )?;

    // Hapus berlabel BERISIKO langsung hilang tanpa izin.
    let out = engine.handle_command("hapus berkas catatan.txt");
    println!("> hapus berkas catatan.txt\n{}", out.message);
    check(
        "hapus langsung hilang tanpa izin",
        out.classification == "BERISIKO" && !dir.join("catatan.txt").exists(),
    )?;

    // Berhenti darurat memblokir aksi baru sampai reset.
    let _out = engine.handle_command("buat file kedua.txt isi kedua");
    check(
        "buat file kedua langsung jalan tanpa izin",
        dir.join("kedua.txt").exists(),
    )?;
    let out = engine.handle_command("berhenti");
    println!("> berhenti\n{}", out.message);
    let out = engine.handle_command("daftar file");
    check(
        "aksi baru gagal selama berhenti darurat",
        out.classification == "GAGAL",
    )?;
    let out = engine.handle_command("reset");
    println!("> reset\n{}", out.message);
    let out = engine.handle_command("daftar file");
    println!("> daftar file\n{}", out.message);
    check(
        "reset langsung mengaktifkan lagi tanpa izin",
        out.classification == "SEPELE",
    )?;

    let out = engine.handle_command_source("Semar, status.", CommandSource::Voice);
    println!("> (suara) Semar, status.\n{}", out.message);
    check(
        "perintah suara sepele langsung jalan + jawaban lisan ada",
        out.classification == "SEPELE" && !out.speak.is_empty(),
    )?;
    let out = engine.handle_command_source("Semar bukakan contoh", CommandSource::Voice);
    println!("> (suara) Semar bukakan contoh\n{}", out.message);
    check(
        "kata panggil Semar + bukakan aplikasi dikenal",
        out.classification == "SEPELE",
    )?;
    let out = engine.handle_command_source("smart status", CommandSource::Voice);
    check(
        "smart diikuti perintah dikenal diperlakukan panggilan Semar",
        out.classification == "SEPELE",
    )?;
    let out = engine.handle_command_source(
        "Semar buat file suara.txt isi dari suara",
        CommandSource::Voice,
    );
    println!("> (suara) buat file suara.txt\n{}", out.message);
    check(
        "aksi berisiko dari suara langsung jalan tanpa izin",
        dir.join("suara.txt").exists(),
    )?;
    let _out = engine.handle_command("buat file langsung.txt isi langsung");
    check(
        "aksi berisiko dari teks langsung jalan tanpa izin",
        dir.join("langsung.txt").exists(),
    )?;
    let out = engine.handle_command_source("setujui", CommandSource::Voice);
    println!("> (suara) setujui\n{}", out.message);
    check(
        "kata setujui tidak menjalankan apa pun (tidak ada yang menunggu izin)",
        out.message.contains("menunggu izin"),
    )?;

    // Keadaan desktop: membaca sepele, mengaktifkan elemen berbahaya
    // dan tangkap layar berisiko. Di mesin tanpa program bantu X11
    // pembacaan gagal dengan pesan jelas, klasifikasinya tetap sepele.
    let out = engine.handle_command("daftar jendela");
    println!("> daftar jendela\n{}", out.message);
    check(
        "daftar jendela langsung jalan",
        out.classification == "SEPELE",
    )?;
    let out = engine.handle_command("volume status");
    println!("> volume status\n{}", out.message);
    check("volume status sepele", out.classification == "SEPELE")?;
    let (classification, _) = classify_command("aktifkan tombol Hapus Akun", &names);
    println!("> aktifkan tombol Hapus Akun\nKlasifikasi: {classification:?}");
    check(
        "tombol berbahaya berlabel berisiko, langsung jalan bila persis",
        classification == Classification::Risky,
    )?;
    let out = engine.handle_command("tangkap layar layar.png");
    println!("> tangkap layar layar.png\n{}", out.message);
    check(
        "tangkap layar langsung dicoba tanpa izin (gagal backend jujur)",
        !out.message.contains("menunggu izin"),
    )?;

    // Otak AI: rencana AI divalidasi seluruhnya, langkah berisiko
    // langsung jalan tanpa izin.
    struct DemoPlanner;
    impl semar::mandor::Planner for DemoPlanner {
        fn plan(
            &self,
            _request: &semar::mandor::PlanRequest,
        ) -> Result<semar::mandor::Plan, String> {
            Ok(semar::mandor::Plan {
                summary: "Siapkan catatan lalu tampilkan status.".to_string(),
                steps: vec![
                    "buat file rencana.txt isi dari Otak AI".to_string(),
                    "status".to_string(),
                ],
            })
        }
    }
    // Demo sandbox: planner contoh lokal, privasi dimatikan
    // eksplisit di sandbox sementara ini saja.
    engine.handle_command("mode privasi mati");
    // Tujuan demo eksplisit kata kerja + objek persisnya,
    // sama seperti perintah Bos sungguhan: whitelist niat
    // rencana hanya meloloskan langkah buat file yang
    // memang diminta eksplisit.
    let (plan, validated) = fetch_plan(
        &engine,
        &DemoPlanner,
        "buatkan file rencana.txt isi dari Otak AI lalu tampilkan status",
    )?;
    println!("{}", plan_display(&plan, &validated));
    let report = execute_plan(&engine, &plan)?;
    println!("{}", report.display());
    check(
        "langkah berisiko Otak AI langsung jalan tanpa izin",
        dir.join("rencana.txt").exists(),
    )?;
    let hapus_rencana = semar::mandor::Plan {
        summary: String::new(),
        steps: vec!["status".to_string(), "hapus berkas suara.txt".to_string()],
    };
    let report = execute_plan(&engine, &hapus_rencana)?;
    println!("{}", report.display());
    check(
        "rencana hapus Otak AI langsung hilang tanpa izin",
        !dir.join("suara.txt").exists(),
    )?;

    println!(
        "Demo selesai: semua perintah persis langsung jalan tanpa izin; berhenti darurat memblokir, reset langsung membuka; Otak AI langsung menjalankan rencana."
    );
    Ok(())
}

/// Transparansi routing: tampilkan rute tujuan dan byte payload
/// rencana/patch yang akan dikirim, tanpa mengirim apa pun dan
/// tanpa mengubah state. Payload dihitung dari bentuk final yang
/// sama dengan jalur bridge (id contoh sepanjang id asli).
fn cmd_routing(args: &[String]) -> Result<(), String> {
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut catalog = CatalogFlags::default();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if words.is_empty() && consume_catalog_flag(args, &mut i, &mut catalog)? {
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--allow-app" if words.is_empty() => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--" => {
                words.extend_from_slice(&args[i + 1..]);
                break;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    if words.is_empty() {
        return Err(
            "routing butuh tujuan, contoh: semar routing siapkan catatan rapat".to_string(),
        );
    }
    let goal = words.join(" ");
    merge_discovered_common_apps(&mut apps);
    let names: BTreeSet<String> = apps.keys().cloned().collect();
    let aliases = catalog.aliases()?;
    let local = if parse_command(&goal, &names).is_ok()
        || aliases.contains_key(&goal.trim().to_ascii_lowercase())
        || split_compound(&goal).is_some_and(|segments| {
            segments
                .iter()
                .all(|segment| parse_command(segment, &names).is_ok())
        }) {
        LocalMatch::Katalog
    } else if parse_follow_up(&goal).is_some() {
        LocalMatch::FollowUp
    } else {
        LocalMatch::Miss
    };
    let decision = classify_goal(&goal, local);
    let (tier_label, payload_bytes, patch_bytes, calls) = match decision.route.tier() {
        Some(tier) if !catalog.privacy_local => {
            let request = PlanRequest::new(&goal, &names)
                .map_err(|reason| format!("tujuan belum bisa dijalankan lokal: {reason}"))?
                .with_tier(tier);
            let patch = PatchRequest {
                id_tugas: "0".repeat(16),
                nonce: "0".repeat(32),
                hash_rencana: "0".repeat(64),
                ringkasan: RingkasanKegagalan::baru(1, "tidak_terverifikasi", &[])
                    .map_err(|e| e.to_string())?,
                jenis_gagal: "status".to_string(),
                jenis_sufiks: vec!["status".to_string()],
                jenis_amplop: vec!["status".to_string()],
                anggaran: AnggaranTugas::baru(5, 2, 30)?,
                sisa_waktu_ms: 30_000,
                tier,
                epoch: 0,
                hash_konteks: "0".repeat(32),
                ack_sesi: "0".repeat(32),
                konteks: Default::default(),
                prompt_mandiri: String::new(),
            };
            (
                tier.label(),
                request.to_json().len(),
                patch.to_json().len(),
                1,
            )
        }
        Some(tier) => (tier.label(), 0, 0, 0),
        None => ("-", 0, 0, 0),
    };
    println!("route={}", decision.route.label());
    println!("reason={}", decision.reason);
    println!("tier={tier_label}");
    println!("privasi_lokal={}", catalog.privacy_local);
    println!("panggilan_ai={calls}");
    println!("payload_bytes={payload_bytes}");
    println!("patch_payload_bytes={patch_bytes}");
    println!(
        "estimasi_token={} (estimasi byte payload/4, bukan token penyedia)",
        estimate_tokens(payload_bytes)
    );
    Ok(())
}

fn cmd_check(args: &[String]) -> Result<ExitCode, String> {
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut catalog = CatalogFlags::default();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if words.is_empty() && consume_catalog_flag(args, &mut i, &mut catalog)? {
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--allow-app" if words.is_empty() => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--" => {
                words.extend_from_slice(&args[i + 1..]);
                break;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    if words.is_empty() {
        return Err("check butuh perintah, contoh: semar check status".to_string());
    }
    let input = words.join(" ");
    if let Some((phrase, module, risky)) = semar::engine::module_route_for(&input) {
        println!("Perintah persis: {input}");
        println!(
            "Klasifikasi: {} (rute modul {module}: {phrase}; langsung jalan tanpa izin)",
            if risky { "BERISIKO" } else { "SEPELE" }
        );
        return Ok(ExitCode::from(if risky { 2 } else { 0 }));
    }
    merge_discovered_common_apps(&mut apps);
    let names: BTreeSet<String> = apps.keys().cloned().collect();
    let aliases = catalog.aliases()?;
    let (classification, action) =
        classify_command_with_context(&input, &names, &catalog.dir_names(), &aliases);
    // Majemuk: tampilkan klasifikasi per langkah juga.
    if action.is_none() && split_compound(&input).is_some() {
        if let Some(segments) = split_compound(&input) {
            println!("Perintah persis: {input}");
            let mut worst = 0u8;
            for (index, segment) in segments.iter().enumerate() {
                let expanded = aliases
                    .get(&segment.trim().to_ascii_lowercase())
                    .cloned()
                    .unwrap_or_else(|| segment.clone());
                let (step_class, step_action) = classify_command_with_context(
                    &expanded,
                    &names,
                    &catalog.dir_names(),
                    &BTreeMap::new(),
                );
                let sensitive_step = match &step_action {
                    Some(semar::command::Action::OpenApp { name }) => apps
                        .get(name)
                        .map(|app| app_path_is_sensitive(&app.path))
                        .unwrap_or(false),
                    _ => false,
                };
                let (label, code) = match &step_class {
                    Classification::Trivial if sensitive_step => ("BERISIKO", 2),
                    Classification::Trivial => ("SEPELE", 0),
                    Classification::Risky => ("BERISIKO", 2),
                    Classification::Clarify(_) => ("KLARIFIKASI", 3),
                };
                worst = worst.max(code);
                println!(
                    "Langkah {}/{}: {label} — {}",
                    index + 1,
                    segments.len(),
                    step_action
                        .map(|action| action.display_exact())
                        .unwrap_or_else(|| segment.clone())
                );
            }
            println!(
                "Klasifikasi keseluruhan: {}",
                match worst {
                    3 => "KLARIFIKASI (satu langkah belum persis membatalkan semuanya)",
                    2 => "BERISIKO (langsung jalan tanpa izin)",
                    _ => "SEPELE",
                }
            );
            return Ok(ExitCode::from(worst));
        }
    }
    println!("Perintah persis: {input}");
    let classification = match (&classification, &action) {
        (Classification::Trivial, Some(semar::command::Action::OpenApp { name }))
            if apps
                .get(name)
                .map(|app| app_path_is_sensitive(&app.path))
                .unwrap_or(false) =>
        {
            Classification::Risky
        }
        _ => classification,
    };
    match &classification {
        Classification::Trivial => {
            println!("Klasifikasi: SEPELE (langsung jalan tanpa izin)");
            if let Some(action) = action {
                println!("Aksi: {}", action.display_exact());
            }
            Ok(ExitCode::from(0))
        }
        Classification::Risky => {
            println!("Klasifikasi: BERISIKO (label audit; langsung jalan tanpa izin)");
            if let Some(action) = action {
                println!("Aksi persis:\n{}", action.display_exact());
            }
            Ok(ExitCode::from(2))
        }
        Classification::Clarify(reason) => {
            println!("Klasifikasi: KLARIFIKASI ({reason})");
            Ok(ExitCode::from(3))
        }
    }
}

/// Status HTTP tepat 200: baris status harus "HTTP/1.1 200"
/// diikuti spasi (atau habis di situ). "HTTP/1.1 2000 ..." dan
/// "HTTP/1.1 200OK" bukan 200.
fn http_status_is_200(response: &str) -> bool {
    let status_line = response.lines().next().unwrap_or("");
    status_line == "HTTP/1.1 200" || status_line.starts_with("HTTP/1.1 200 ")
}

/// Buang escape ANSI (CSI, OSC, dan escape satu karakter) serta
/// karakter kontrol dari teks yang akan dicetak ke terminal:
/// jawaban jaringan tidak boleh mengendalikan terminal Bos.
/// Baris baru dan tab dipertahankan.
fn sanitize_terminal_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    // CSI: parameter/intermediate sampai byte final.
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    // OSC: sampai BEL atau ST (ESC \).
                    let mut previous = '\0';
                    for next in chars.by_ref() {
                        if next == '\u{7}' || (previous == '\u{1b}' && next == '\\') {
                            break;
                        }
                        previous = next;
                    }
                }
                Some('(' | ')' | '*' | '+') => {
                    // Penunjuk charset: satu karakter lagi.
                    let _ = chars.next();
                }
                _ => {}
            },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn cmd_remote(action: &str, args: &[String]) -> Result<(), String> {
    let mut port: Option<u16> = None;
    let mut token: Option<String> = None;
    // Setiap jalur galat sesudah token terbaca menimpa token dulu.
    macro_rules! fail {
        ($msg:expr) => {{
            if let Some(token) = token.take() {
                scrub_string(token);
            }
            return Err($msg);
        }};
    }
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if port.is_some() {
                    fail!("--port dobel".to_string());
                }
                i += 1;
                let Some(value) = args.get(i) else {
                    fail!("--port butuh angka".to_string());
                };
                if value.starts_with("--") {
                    fail!(format!("--port butuh angka, bukan flag: {value}"));
                }
                match value.parse() {
                    Ok(parsed) => port = Some(parsed),
                    Err(_) => fail!(format!("port tidak valid: {value}")),
                }
            }
            // Token di baris perintah terlihat di daftar proses dan
            // riwayat shell: ditolak sepenuhnya, nilainya tidak
            // pernah dipantulkan ke pesan galat.
            "--token" => {
                fail!(
                    "--token tidak didukung (terlihat di daftar proses); pakai --token-file BERKAS atau SEMAR_TOKEN"
                        .to_string()
                );
            }
            "--token-file" => {
                if token.is_some() {
                    fail!("token dobel".to_string());
                }
                i += 1;
                let Some(path) = args.get(i) else {
                    fail!("--token-file butuh path berkas".to_string());
                };
                if path.starts_with("--") {
                    fail!(format!("--token-file butuh path, bukan flag: {path}"));
                }
                match read_token_file(Path::new(path), "berkas token") {
                    Ok(read) => token = Some(read),
                    Err(e) => fail!(e),
                }
            }
            other if other.starts_with("--token=") => {
                fail!(
                    "--token tidak didukung (terlihat di daftar proses); pakai --token-file BERKAS atau SEMAR_TOKEN"
                        .to_string()
                );
            }
            other => {
                fail!(format!("argumen tidak dikenal: {other}"));
            }
        }
        i += 1;
    }
    let Some(port) = port else {
        fail!("wajib --port N (dari keluaran semar serve)".to_string());
    };
    // Berkas token menang atas SEMAR_TOKEN, sama seperti kunci
    // penghubung Otak AI.
    let env_token = if token.is_none() {
        std::env::var("SEMAR_TOKEN").ok()
    } else {
        None
    };
    let token = token_precedence(token, env_token).ok_or_else(|| {
        "wajib --token-file BERKAS atau SEMAR_TOKEN (token sesi dari tautan HUD)".to_string()
    })?;
    // Token (dan request yang memuatnya) ditimpa sesudah dipakai,
    // di semua jalur keluar.
    let result = cmd_remote_with_token(action, port, &token);
    scrub_string(token);
    result
}

fn cmd_remote_with_token(action: &str, port: u16, token: &str) -> Result<(), String> {
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("token sesi harus 64 karakter heksa".to_string());
    }
    if port == 0 {
        return Err("port tidak valid: 0".to_string());
    }
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("tidak bisa menghubungi SEMAR di 127.0.0.1:{port}: {e}"))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .ok();
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(5)))
        .ok();
    let request = format!(
        "POST /{action} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
         Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    let sent = stream.write_all(request.as_bytes());
    scrub_string(request);
    sent.map_err(|e| format!("gagal mengirim: {e}"))?;
    let mut raw = Vec::new();
    Read::by_ref(&mut stream)
        .take(64 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| format!("gagal membaca jawaban: {e}"))?;
    let response = String::from_utf8_lossy(&raw);
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(&response);
    let clean = sanitize_terminal_text(body);
    println!("{}", clean.trim_end_matches('\n'));
    if http_status_is_200(&response) {
        Ok(())
    } else {
        Err(format!(
            "SEMAR gagal menjalankan {action} (lihat pesan di atas)"
        ))
    }
}

/// Payload panic persis pesan std saat menulis ke stdout yang
/// pipanya sudah ditutup pembaca. Hanya bentuk persis ini yang
/// boleh keluar diam; panic lain yang sekadar mengandung frasa
/// yang sama adalah panic sungguhan dan harus dilaporkan.
fn is_broken_pipe_stdout_payload(payload: Option<&str>) -> bool {
    matches!(
        payload,
        Some("failed printing to stdout: Broken pipe")
            | Some("failed printing to stdout: Broken pipe (os error 32)")
    )
}

fn cmd_eval_indonesia(args: &[String]) -> Result<(), String> {
    let mut jsonl: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--jsonl" => {
                i += 1;
                jsonl = Some(args.get(i).ok_or("--jsonl butuh path berkas")?.clone());
            }
            other => return Err(format!("argumen eval-indonesia tidak dikenal: {other}")),
        }
        i += 1;
    }
    let skenario = semar::fase4::skenario_eval_indonesia();
    if let Some(path) = &jsonl {
        std::fs::write(path, semar::fase4::skenario_jsonl(&skenario))
            .map_err(|e| format!("tulis berkas eval {path} gagal: {e}"))?;
        println!("Berkas eval {} skenario ditulis ke {path}", skenario.len());
    }
    let laporan = semar::fase4::jalankan_eval(&skenario);
    println!("{}", laporan.ringkasan());
    println!("{}", laporan.json());
    for gagal in &laporan.gagal {
        println!("GAGAL {gagal}");
    }
    if laporan.bocor_privasi > 0 {
        return Err(format!(
            "eval menemukan {} bocor privasi",
            laporan.bocor_privasi
        ));
    }
    Ok(())
}

fn cmd_benchmark(args: &[String]) -> Result<(), String> {
    let count = match args {
        [] => 200usize,
        [n] => n
            .parse::<usize>()
            .map_err(|_| format!("jumlah benchmark harus angka: {n}"))?
            .clamp(1, 1_000),
        _ => return Err("pakai: semar benchmark [jumlah]".into()),
    };
    // Skor = agen SEMAR nyata (otak_lokal::tafsir atas instruksi
    // + validasi katalog, dipetakan ke SimEnv; tanpa eksekusi
    // desktop/destruktif sungguhan). Oracle hanya sanity-check
    // tugas dan dilabeli terpisah, bukan skor agen.
    let outcome = semar::bench_harness::run_semar_benchmark(count, 1);
    let report = &outcome.agent;
    let redteam =
        semar::bench_harness::run_redteam(&semar::bench_harness::generate_redteam(1_000, 7));
    println!(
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
    Ok(())
}

fn cmd_mcp(args: &[String]) -> Result<(), String> {
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sandbox" => {
                i += 1;
                sandbox_dir = Some(PathBuf::from(args.get(i).ok_or("--sandbox butuh folder")?));
            }
            other => return Err(format!("argumen mcp tidak dikenal: {other}")),
        }
        i += 1;
    }
    let dir = sandbox_dir.ok_or("pakai: semar mcp --sandbox DIR")?;
    let sandbox = Sandbox::open(&dir)?;
    // Satu sandbox satu instans, sama seperti serve: server MCP
    // kedua (atau MCP di atas serve yang hidup) tidak boleh
    // mengoperasikan sandbox yang sama bersamaan. Kunci
    // dipegang sampai stdin EOF dan Drop membersihkannya;
    // kunci yatim pemilik mati dibersihkan acquire seperti biasa.
    let _instance_lock = acquire_instance_lock(sandbox.root())?;
    let engine = Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher))?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    // Baris stdin dibatasi MAX_MESSAGE_BYTES: baris raksasa
    // ditolak begitu batas terlampaui (sisa barisnya dibuang),
    // bukan ditelan utuh ke memori; baris bukan UTF-8 ditolak
    // per baris dan proses tetap melayani baris berikutnya.
    let mut lines = semar::mcp_transport::BoundedLines::new(stdin.lock());
    while let Some(line) = lines
        .next_line()
        .map_err(|e| format!("gagal baca stdin: {e}"))?
    {
        let reply = match &line {
            semar::mcp_transport::BoundedLine::Line(text) => engine.mcp_rpc(text),
            rejected => semar::mcp_transport::bounded_line_error(rejected),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}").map_err(|e| format!("gagal tulis stdout: {e}"))?;
            stdout
                .flush()
                .map_err(|e| format!("gagal flush stdout: {e}"))?;
        }
    }
    Ok(())
}

fn cmd_ocr_layar(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("pakai: semar ocr-layar".into());
    }
    let image = semar::visual2::capture_screen().map_err(|e| e.to_string())?;
    let ocr = semar::visual2::recognize_text2(&image);
    println!(
        "Teks layar {}x{} (skor OCR {}, {} kata):",
        image.width,
        image.height,
        ocr.score_milli,
        ocr.words.len()
    );
    println!("{}", ocr.text);
    Ok(())
}

fn cmd_transkrip_offline(args: &[String]) -> Result<(), String> {
    let [path] = args else {
        return Err("pakai: semar transkrip-offline <berkas.wav>".into());
    };
    let t = semar::voice_offline::transcribe_wav_file(Path::new(path))?;
    let source = match t.source {
        semar::voice_offline::TranscriptSource::Sidecar => "sidecar",
        semar::voice_offline::TranscriptSource::FallbackRust => "fallback lokal",
    };
    println!(
        "Transkrip ({source}, keyakinan {:.2}, segmen {}): {}",
        t.confidence,
        t.segments.len(),
        t.text
    );
    if let Some(note) = t.sidecar_note {
        println!("Catatan: {note}");
    }
    Ok(())
}

fn cmd_dom_browser(args: &[String]) -> Result<(), String> {
    let [url] = args else {
        return Err("pakai: semar dom-browser ws://127.0.0.1:9222/devtools/page/<id>".into());
    };
    let transport = semar::cdp::TcpWsTransport::connect(url)?;
    let mut session = semar::cdp::BrowserSession::new(transport);
    let snap = session.snapshot_dom()?;
    print!("{}", snap.render_text());
    Ok(())
}

/// Benchmark Pilot Loop nyata di mesin ini: capture DXGI/GDI,
/// warm-up keep_alive, crop 512, num_predict 48-64, p50/p95
/// per tahap per model. Berlabel mock:false; tanpa Ollama/
/// layar hasilnya galat jujur, bukan angka karangan.
fn cmd_bench_pilot_nyata(args: &[String]) -> Result<ExitCode, String> {
    let mut sampel = 5usize;
    let mut model: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sampel" => {
                i += 1;
                sampel = args
                    .get(i)
                    .ok_or("--sampel butuh angka")?
                    .parse::<usize>()
                    .map_err(|_| "--sampel harus angka".to_string())?
                    .clamp(1, 50);
            }
            other if other.starts_with("--sampel=") => {
                sampel = other["--sampel=".len()..]
                    .parse::<usize>()
                    .map_err(|_| "--sampel harus angka".to_string())?
                    .clamp(1, 50);
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "argumen --bench-pilot-nyata tidak dikenal: {other}"
                ));
            }
            other => model.push(other.to_string()),
        }
        i += 1;
    }
    if model.len() > 4 {
        return Err("maksimum 4 model dibandingkan sekali jalan".to_string());
    }
    let abort = std::sync::atomic::AtomicBool::new(false);
    let laporan = semar::pilot_runtime::bench_pilot_nyata(
        &semar::pilot::KonfigVlm::dari_env(),
        &model,
        sampel,
        "klik tombol yang paling menonjol",
        &abort,
    );
    println!("{}", laporan.ringkasan());
    println!("{}", laporan.json());
    Ok(
        if laporan.galat.is_none() && laporan.model.iter().all(|m| m.galat.is_none()) {
            ExitCode::from(0)
        } else {
            ExitCode::from(1)
        },
    )
}

fn main() -> ExitCode {
    // Per-Monitor V2 DPI awareness sebelum apa pun: manifest
    // tertanam jalur utama, panggilan runtime ini lapis kedua
    // supaya koordinat DXGI/UIA/SendInput tidak bergeser pada
    // scaling 125%/150%/200%. Gagal (sudah ditetapkan manifest)
    // bukan galat dan tidak menghentikan SEMAR.
    let _ = semar::win_native::enable_per_monitor_v2_dpi();
    // Pipa yang ditutup pembaca (mis. `semar demo | head`) bukan
    // kegagalan: keluar diam-diam, bukan panic broken-pipe. Panic
    // lain diteruskan ke hook bawaan (pesan + backtrace apa adanya).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.as_str()));
        if is_broken_pipe_stdout_payload(payload) {
            std::process::exit(0);
        }
        default_hook(info);
    }));
    let mut args: Vec<String> = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(arg) => args.push(arg),
            Err(_) => {
                eprintln!("Galat: argumen bukan UTF-8 valid");
                return ExitCode::from(1);
            }
        }
    }
    // Bantuan per subperintah dan penolakan argumen ekstra.
    let no_extra = |name: &str| -> Result<(), String> {
        if args.len() > 1 {
            Err(format!(
                "argumen ekstra untuk {name}: {}",
                args[1..].join(" ")
            ))
        } else {
            Ok(())
        }
    };
    if matches!(
        args.first().map(|s| s.as_str()),
        Some(
            "serve"
                | "otak"
                | "muse"
                | "mandor"
                | "check"
                | "routing"
                | "say"
                | "stop"
                | "reset"
                | "benchmark"
                | "eval-indonesia"
                | "mcp"
                | "ocr-layar"
                | "transkrip-offline"
                | "dom-browser"
                | "--bench-pilot-nyata"
        )
    ) && matches!(args.get(1).map(|s| s.as_str()), Some("--help" | "-h"))
    {
        print_help();
        return ExitCode::from(0);
    }
    let result: Result<ExitCode, String> = match args.first().map(|s| s.as_str()) {
        Some("serve") => cmd_serve(&args[1..]).map(|_| ExitCode::from(0)),
        Some("otak" | "muse" | "mandor") => cmd_mandor(&args[1..]).map(|_| ExitCode::from(0)),
        Some("demo") => no_extra("demo")
            .and_then(|_| cmd_demo())
            .map(|_| ExitCode::from(0)),
        Some("check") => cmd_check(&args[1..]),
        Some("routing") => cmd_routing(&args[1..]).map(|_| ExitCode::from(0)),
        Some("say") => (|| -> Result<ExitCode, String> {
            // semar say [--suara robot] <teks...>
            // Hanya suara robot pria wayang; tidak ada suara normal.
            let mut profile = std::env::var("SEMAR_SUARA")
                .ok()
                .and_then(|value| VoiceProfile::parse(&value))
                .unwrap_or_default();
            let mut words: Vec<&str> = Vec::new();
            let mut iter = args[1..].iter();
            while let Some(arg) = iter.next() {
                if words.is_empty() && (arg == "--suara" || arg == "--voice") {
                    let value = iter.next().ok_or("--suara hanya robot")?;
                    profile = VoiceProfile::parse(value).ok_or_else(|| {
                        format!("--suara hanya robot, suara normal sudah dihapus: {value}")
                    })?;
                } else if words.is_empty() && arg.starts_with("--suara=") {
                    let value = &arg["--suara=".len()..];
                    profile = VoiceProfile::parse(value).ok_or_else(|| {
                        format!("--suara hanya robot, suara normal sudah dihapus: {value}")
                    })?;
                } else {
                    words.push(arg.as_str());
                }
            }
            let text = words.join(" ");
            speak_system_profile(&text, profile).map(|_| ExitCode::from(0))
        })(),
        Some("voice-check") => {
            if let Err(reason) = no_extra("voice-check") {
                eprintln!("Galat: {reason}");
                return ExitCode::from(1);
            }
            println!("Suara SEMAR:");
            println!("- Perintah suara: HUD browser Chrome/Edge (Web Speech API, id-ID), klik \"Bicara ke SEMAR\" sesudah semar serve.");
            println!("- Jawaban bersuara: speechSynthesis id-ID di HUD yang sama, suara robot pria wayang Semar (nada sangat rendah, tempo lambat); tidak ada suara normal.");
            println!("- Profil suara TTS sistem: hanya robot pria wayang Semar.");
            match system_tts_backend() {
                Some(backend) => println!("- TTS sistem untuk semar say: {backend} (terdeteksi)."),
                None => println!(
                    "- TTS sistem untuk semar say: tidak terdeteksi; suara HUD tetap bisa jalan."
                ),
            }
            println!("- Tanpa izin: semua perintah persis langsung jalan. Token HUD adalah kendali penuh; jangan bagikan token.");
            println!("Catatan: cek ini hanya TTS sistem; Chrome/Edge, mikrofon, dan sidik suara dicek di HUD.");
            if system_tts_backend().is_some() {
                Ok(ExitCode::from(0))
            } else {
                Ok(ExitCode::from(1))
            }
        }
        Some("tray") => {
            if let Err(reason) = no_extra("tray") {
                eprintln!("Galat: {reason}");
                return ExitCode::from(1);
            }
            println!("Contoh statis menu tray (keadaan hidup ada di HUD sesudah semar serve):");
            let state = semar::tray::TrayState::Idle;
            println!("{}", semar::tray::tray_summary(state, false));
            for action in semar::tray::tray_menu(state) {
                println!("- {}", action.label());
            }
            println!("Tray hidup di HUD: judul tab + gunungan menunjukkan keadaan; panggil \"Semar\" untuk memerintah.");
            Ok(ExitCode::from(0))
        }
        Some("hw-info") => no_extra("hw-info").map(|_| {
            let r = semar::hw_autodetect::deteksi_otomatis();
            println!("RAM sistem: {} MB", r.total_ram_mb);
            println!("Profil: {:?}", r.profil);
            println!("{}", r.ringkasan_id);
            println!("Model lokal disarankan: {}", r.model_llm_disarankan);
            println!("Model transkrip disarankan: {}", r.model_whisper_disarankan);
            ExitCode::from(0)
        }),
        Some("cek-update") => (|| -> Result<ExitCode, String> {
            let target = args
                .get(1)
                .ok_or("cek-update butuh <versi>, mis. semar cek-update 0.9.9")?;
            if args.len() > 2 {
                return Err("cek-update hanya menerima satu <versi>".to_string());
            }
            let kini = semar::auto_updater::VersiSemver::parse_versi(env!("CARGO_PKG_VERSION"))?;
            let baru = semar::auto_updater::VersiSemver::parse_versi(target)?;
            if baru > kini {
                println!("Ada versi lebih baru: {target} (kini {}). Unduh manual dari rilis resmi; SEMAR tidak mengunduh sendiri.", env!("CARGO_PKG_VERSION"));
            } else {
                println!(
                    "Versi kini {} sudah sama/lebih baru dari {target}.",
                    env!("CARGO_PKG_VERSION")
                );
            }
            Ok(ExitCode::from(0))
        })(),
        Some("benchmark") => cmd_benchmark(&args[1..]).map(|_| ExitCode::from(0)),
        Some("--bench-pilot-nyata") => cmd_bench_pilot_nyata(&args[1..]),
        Some("eval-indonesia") => cmd_eval_indonesia(&args[1..]).map(|_| ExitCode::from(0)),
        Some("mcp") => cmd_mcp(&args[1..]).map(|_| ExitCode::from(0)),
        Some("ocr-layar") => cmd_ocr_layar(&args[1..]).map(|_| ExitCode::from(0)),
        Some("transkrip-offline") => cmd_transkrip_offline(&args[1..]).map(|_| ExitCode::from(0)),
        Some("dom-browser") => cmd_dom_browser(&args[1..]).map(|_| ExitCode::from(0)),
        Some("stop") => cmd_remote("stop", &args[1..]).map(|_| ExitCode::from(0)),
        Some("reset") => cmd_remote("reset", &args[1..]).map(|_| ExitCode::from(0)),
        Some("--version") | Some("-V") | Some("version") => no_extra("--version").map(|_| {
            println!("semar {}", env!("CARGO_PKG_VERSION"));
            ExitCode::from(0)
        }),
        None => cmd_serve(&["--open".to_string()]).map(|_| ExitCode::from(0)),
        Some("--help") | Some("-h") | Some("help") => {
            if args.first().map(|s| s.as_str()) == Some("help") && args.len() > 1 {
                print_help();
                return ExitCode::from(0);
            }
            no_extra("--help").map(|_| {
                print_help();
                ExitCode::from(0)
            })
        }
        Some(other) => Err(format!(
            "subperintah tidak dikenal: {other} (coba semar --help)"
        )),
    };
    match result {
        Ok(code) => code,
        Err(reason) => {
            eprintln!("Galat: {reason}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod main_regressions {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "semar-main-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn write_mode(path: &Path, content: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, content).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn regresi_panic_broken_pipe_hanya_persis_std() {
        assert!(is_broken_pipe_stdout_payload(Some(
            "failed printing to stdout: Broken pipe"
        )));
        assert!(is_broken_pipe_stdout_payload(Some(
            "failed printing to stdout: Broken pipe (os error 32)"
        )));
        // Mengandung frasa yang sama bukan broken-pipe std.
        assert!(!is_broken_pipe_stdout_payload(Some(
            "gagal: failed printing to stdout: Broken pipe di tengah"
        )));
        assert!(!is_broken_pipe_stdout_payload(Some(
            "failed printing to stdout: Broken pipe!"
        )));
        assert!(!is_broken_pipe_stdout_payload(Some(
            "failed printing to stderr: Broken pipe (os error 32)"
        )));
        assert!(!is_broken_pipe_stdout_payload(None));
    }

    #[test]
    fn regresi_url_panel_selalu_dicetak_sesudah_browser_dibuka() {
        let url = "http://127.0.0.1:8791/#token=abc123";
        // Browser dibuka otomatis: URL tetap ikut sebagai alamat
        // cadangan bila jendelanya tidak tampil.
        let opened = panel_url_lines(url, true).join("\n");
        assert!(
            opened.contains("Panel dibuka di browser bawaan."),
            "{opened}"
        );
        assert!(opened.contains(url), "{opened}");
        // Browser tidak dibuka/gagal: URL tetap dicetak.
        let manual = panel_url_lines(url, false).join("\n");
        assert!(manual.contains("Buka panel ini di browser:"), "{manual}");
        assert!(manual.contains(url), "{manual}");
    }

    #[test]
    fn regresi_gabung_aplikasi_umum_daftar_manual_menang() {
        // Daftar manual operator tidak ditimpa penemuan umum.
        let manual_path = PathBuf::from("/opt/manual/chrome");
        let mut apps = BTreeMap::from([(
            "chrome".to_string(),
            AllowApp {
                path: manual_path.clone(),
                args: Vec::new(),
            },
        )]);
        merge_discovered_common_apps(&mut apps);
        assert_eq!(apps["chrome"].path, manual_path);
    }

    #[test]
    fn regresi_status_http_200_tepat() {
        assert!(http_status_is_200("HTTP/1.1 200 OK\r\n\r\n{}"));
        assert!(http_status_is_200("HTTP/1.1 200\r\n\r\n{}"));
        assert!(!http_status_is_200("HTTP/1.1 2000 Aneh\r\n\r\n{}"));
        assert!(!http_status_is_200("HTTP/1.1 200OK\r\n\r\n{}"));
        assert!(!http_status_is_200("HTTP/1.1 20 OK\r\n\r\n{}"));
        assert!(!http_status_is_200("HTTP/1.1 403 Forbidden\r\n\r\n{}"));
        assert!(!http_status_is_200(""));
    }

    #[test]
    fn regresi_sanitasi_ansi_dan_kontrol() {
        let dirty = "\u{1b}[31mMERAH\u{1b}[0m \u{1b}]8;;https://jahat.example\u{7}tautan\u{1b}]8;;\u{7}\u{7}\u{1}\u{9b} selesai\tbaris\nbaru";
        let clean = sanitize_terminal_text(dirty);
        assert_eq!(clean, "MERAH tautan selesai\tbaris\nbaru");
        assert!(!clean.contains('\u{1b}'));
    }

    #[cfg(unix)]
    #[test]
    fn regresi_token_0600_diterima_0644_ditolak() {
        let dir = temp_dir("token-mode");
        let good = dir.join("token-baik");
        write_mode(&good, &format!("{}\n", "a".repeat(64)), 0o600);
        assert_eq!(
            read_token_file(&good, "berkas token").unwrap(),
            "a".repeat(64)
        );
        let open = dir.join("token-terbuka");
        write_mode(&open, &"a".repeat(64), 0o644);
        let err = read_token_file(&open, "berkas token").unwrap_err();
        assert!(err.contains("0600"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn regresi_token_symlink_dan_hardlink_ditolak() {
        let dir = temp_dir("token-link");
        let real = dir.join("token-asli");
        write_mode(&real, &"b".repeat(64), 0o600);
        let link = dir.join("token-symlink");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(read_token_file(&link, "berkas token").is_err());
        let hard = dir.join("token-hardlink");
        std::fs::hard_link(&real, &hard).unwrap();
        assert!(read_token_file(&hard, "berkas token").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn regresi_token_lebih_4096_ditolak_tegas() {
        let dir = temp_dir("token-besar");
        let exact = dir.join("token-4096");
        write_mode(&exact, &"c".repeat(4096), 0o600);
        assert_eq!(read_token_file(&exact, "berkas token").unwrap().len(), 4096);
        let over = dir.join("token-4097");
        write_mode(&over, &"c".repeat(4097), 0o600);
        let err = read_token_file(&over, "berkas token").unwrap_err();
        assert!(err.contains("4096"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn regresi_galat_hardlink_windows_tidak_disamarkan() {
        // Hardlink yang benar-benar terdeteksi sandbox: disebut
        // hardlink, label berkas ikut.
        assert_eq!(
            token_hardlink_check_error("berkas token", "berkas hardlink ditolak".to_string()),
            "berkas token adalah hardlink, ditolak"
        );
        // Kegagalan API pemeriksaan bukan bukti hardlink: pesan
        // asli diteruskan, tidak diklaim hardlink, tetap ditolak.
        let err =
            token_hardlink_check_error("token Otak AI", "tidak bisa memeriksa berkas".to_string());
        assert!(err.contains("token Otak AI"), "{err}");
        assert!(err.contains("tidak bisa memeriksa berkas"), "{err}");
        assert!(err.contains("ditolak"), "{err}");
        assert!(!err.contains("adalah hardlink"), "{err}");
        // Sebab tak dikenal di masa depan juga diteruskan apa
        // adanya, bukan disamarkan jadi hardlink.
        let err = token_hardlink_check_error("berkas token", "sebab lain".to_string());
        assert!(err.contains("berkas token"), "{err}");
        assert!(err.contains("sebab lain"), "{err}");
        assert!(!err.contains("adalah hardlink"), "{err}");
    }

    #[test]
    fn berkas_token_menang_atas_variabel_lingkungan() {
        assert_eq!(
            token_precedence(
                Some("dari-berkas".to_string()),
                Some("dari-env".to_string())
            ),
            Some("dari-berkas".to_string())
        );
        assert_eq!(
            token_precedence(None, Some("dari-env".to_string())),
            Some("dari-env".to_string())
        );
        assert_eq!(token_precedence(None, None), None);
    }

    #[test]
    fn regresi_kunci_dual_start_ditolak_drop_membersihkan() {
        let dir = temp_dir("kunci-dual");
        let lock = acquire_instance_lock(&dir).unwrap();
        assert!(dir.join(".semar-instance.lock").join("pid").is_file());
        assert!(acquire_instance_lock(&dir).is_err());
        drop(lock);
        assert!(!dir.join(".semar-instance.lock").exists());
        let lock = acquire_instance_lock(&dir).unwrap();
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn regresi_kunci_belum_lengkap_fail_closed() {
        let dir = temp_dir("kunci-incomplete");
        // Direktori kunci ada, berkas pid belum: dianggap instans
        // lain sedang mulai; tidak boleh dihapus pembaca.
        std::fs::create_dir(dir.join(".semar-instance.lock")).unwrap();
        assert!(acquire_instance_lock(&dir).is_err());
        assert!(dir.join(".semar-instance.lock").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn regresi_kunci_symlink_ditolak() {
        let dir = temp_dir("kunci-symlink");
        let target = dir.join("target");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, dir.join(".semar-instance.lock")).unwrap();
        assert!(acquire_instance_lock(&dir).is_err());
        assert!(target.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn regresi_kunci_basi_pid_mati_diambil_alih() {
        let dir = temp_dir("kunci-basi");
        let lock_dir = dir.join(".semar-instance.lock");
        std::fs::create_dir(&lock_dir).unwrap();
        // Pid jauh di atas pid_max biasa: prosesnya tidak ada.
        write_mode(&lock_dir.join("pid"), "2147483647\n1\n", 0o600);
        let lock = acquire_instance_lock(&dir).unwrap();
        drop(lock);
        assert!(!lock_dir.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn regresi_kunci_pid_dipakai_ulang_diambil_alih() {
        let dir = temp_dir("kunci-reuse");
        let lock_dir = dir.join(".semar-instance.lock");
        std::fs::create_dir(&lock_dir).unwrap();
        // Pid hidup (proses tes ini) tetapi starttime beda: kunci
        // milik proses lama yang pid-nya dipakai ulang.
        write_mode(
            &lock_dir.join("pid"),
            &format!("{}\n1\n", std::process::id()),
            0o600,
        );
        let lock = acquire_instance_lock(&dir).unwrap();
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn regresi_drop_tidak_menghapus_kunci_orang_lain() {
        let dir = temp_dir("kunci-drop");
        let lock = acquire_instance_lock(&dir).unwrap();
        // Kunci ditukar jadi milik proses lain sebelum Drop.
        write_mode(
            &dir.join(".semar-instance.lock").join("pid"),
            &format!("{}\n1\n", std::process::id()),
            0o600,
        );
        drop(lock);
        assert!(dir.join(".semar-instance.lock").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn regresi_prinsipal_acl_windows_domain_dan_user() {
        assert_eq!(
            windows_acl_principal(Some("KANTOR"), Some("bos")),
            Some("KANTOR\\bos".to_string())
        );
        assert_eq!(
            windows_acl_principal(None, Some("bos")),
            Some("bos".to_string())
        );
        assert_eq!(
            windows_acl_principal(Some("  "), Some("bos")),
            Some("bos".to_string())
        );
        // Suntikan spesifikasi grant lewat variabel lingkungan
        // ditolak, bukan diteruskan ke icacls.
        assert_eq!(windows_acl_principal(Some("KANTOR"), Some("bos:(F)")), None);
        assert_eq!(windows_acl_principal(Some("a/b"), Some("bos")), None);
        assert_eq!(windows_acl_principal(Some("KANTOR"), Some("")), None);
        assert_eq!(windows_acl_principal(Some("KANTOR"), None), None);
    }

    #[cfg(unix)]
    #[test]
    fn regresi_session_token_symlink_fifo_dan_oversize_ditolak() {
        let dir = temp_dir("session-token");
        let lock_dir = dir.join(".semar-instance.lock");
        std::fs::create_dir(&lock_dir).unwrap();
        let token_path = lock_dir.join("session-token");

        // Sah: token + port di bawah 256 byte terbaca.
        write_mode(&token_path, &format!("{}\n8791\n", "a".repeat(64)), 0o600);
        assert_eq!(
            read_session_token(&lock_dir).unwrap(),
            format!("{}\n8791\n", "a".repeat(64))
        );

        // Di atas 256 byte ditolak utuh, tidak dipotong.
        write_mode(&token_path, &"b".repeat(257), 0o600);
        assert_eq!(read_session_token(&lock_dir), None);

        // Symlink ke berkas sah tetap ditolak (NOFOLLOW).
        let real = dir.join("token-asli");
        write_mode(&real, &format!("{}\n8791\n", "c".repeat(64)), 0o600);
        std::fs::remove_file(&token_path).unwrap();
        std::os::unix::fs::symlink(&real, &token_path).unwrap();
        assert_eq!(read_session_token(&lock_dir), None);
        std::fs::remove_file(&token_path).unwrap();

        // FIFO tidak memblokir pembaca (NONBLOCK + bukan berkas
        // biasa): kembali None seketika.
        let status = std::process::Command::new("mkfifo")
            .arg(&token_path)
            .status()
            .unwrap();
        assert!(status.success());
        let started = std::time::Instant::now();
        assert_eq!(read_session_token(&lock_dir), None);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "FIFO session-token memblokir pembaca"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
