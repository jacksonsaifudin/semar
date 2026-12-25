//! CLI SEMAR.
//!
//! - `semar serve --sandbox DIR [--allow-app nama=/path/absolut]...`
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
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher, SystemLauncher};
use semar::mandor::{
    execute_plan, execute_plan_replan, preview_display, preview_plan, preview_plan_routed,
    AnggaranTugas, HttpPlanner, MandorConfig, MandorReplanHook, PatchRequest, PlanRequest,
    RingkasanKegagalan,
};
use semar::routing::{classify as classify_goal, estimate_tokens, LocalMatch, MAX_TOKEN_BUDGET};
use semar::sandbox::Sandbox;
use semar::server::Server;
use semar::voice::{speak_system, system_tts_backend, CommandSource};

fn print_help() {
    println!(
        "SEMAR — asisten kontrol komputer, izin hanya untuk aksi berisiko.\n\
         \n\
         Pakai:\n\
         \x20 semar serve --sandbox DIR [--allow-app nama=/path/absolut]...\n\
         \x20       [--mandor-url http://127.0.0.1:PORT/plan] [--mandor-token-file BERKAS]\n\
         \x20 semar mandor --sandbox DIR --mandor-url http://127.0.0.1:PORT/plan\n\
         \x20       [--mandor-token-file BERKAS] [--allow-app nama=/path/absolut]... <tujuan...>\n\
         \x20 semar demo\n\
         \x20 semar check [--allow-app nama=/path/absolut]... <perintah...>\n\
         \x20 semar routing [--allow-app nama=/path/absolut]... <tujuan...>\n\
         \x20       (tampilkan rute lokal/klarifikasi/model + byte payload;\n\
         \x20        tidak mengirim apa pun)\n\
         \x20 Flag katalog (serve/mandor/check/routing): --allow-dir nama=/path/absolut\n\
         \x20       (folder hanya-baca ter-pin), --alias-file BERKAS (di luar sandbox),\n\
         \x20       --tz-offset +07:00 (offset zona jam/alarm/briefing),\n\
         \x20       --privasi-lokal (mode privasi nyala: nol egress bridge),\n\
         \x20       --anggaran-token N (plafon token estimasi per tugas Mandor)\n\
         \x20 semar say <teks...>              (SEMAR membacakan teks)\n\
         \x20 semar voice-check                (cek kesiapan suara)\n\
         \x20 semar tray                       (menu + keadaan tray)\n\
         \x20 semar --version                  (versi)\n\
         \x20 semar stop --port N --token-file BERKAS\n\
         \x20 semar reset --port N --token-file BERKAS\n\
         \n\
         Perintah teks (Indonesia/Inggris):\n\
         \x20 status | berhenti/stop | reset\n\
         \x20 notifikasi/notify <teks>\n\
         \x20 daftar/list file\n\
         \x20 baca/read <path-di-sandbox>\n\
         \x20 buat/create file <path> <isi...>   (berisiko: wajib persetujuan)\n\
         \x20 buka/open <aplikasi-daftar-izin>   (sepele)\n\
         \x20 buka/open https://...              (berisiko: wajib persetujuan)\n\
         \x20 ketik/type <teks> | tekan/press <tombol> | klik/click kiri|kanan [ganda] [x y]\n\
         \x20 kursor <x> <y> | gulir/scroll atas|bawah | fokus/focus <aplikasi>\n\
         \x20 tutup/close <aplikasi> | volume naik|turun|bisu|nyala|toggle|status | pengaturan [halaman]\n\
         \x20 daftar jendela | jendela aktif | daftar elemen   (sepele: baca keadaan)\n\
         \x20 aktifkan tombol <nama> | ketik di kolom <nama> <teks>  (berisiko)\n\
         \x20 tangkap layar <path.png>   (berisiko, sandbox saja)\n\
         \n\
         Suara: buka HUD lalu klik \"Bicara ke SEMAR\" (Chrome/Edge,\n\
         Bahasa Indonesia). SEMAR menjawab bersuara; suara Bos mutlak,\n\
         aksi berisiko yang diucapkan langsung dijalankan.\n\
         Izin hanya untuk aksi berisiko. Shell bebas, hapus, kata sandi,\n\
         uang, dan URL lokal/privat selalu ditolak.\n\
         Kode keluar check: 0 sepele, 2 berisiko, 3 BLOCK, 1 galat.\n\
         Kunci penghubung SEMAR-Mandor wajib untuk bridge: jalur utama\n\
         --mandor-token-file BERKAS (path berkas token pilihan Bos;\n\
         di Unix berizin 0600, di Windows bukan symlink/hardlink dan\n\
         ACL-nya tanggung jawab pemilik), alternatifnya variabel\n\
         SEMAR_MANDOR_TOKEN.\n\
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
    // Di CLI, aplikasi izin wajib benar-benar ada: check tidak boleh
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
/// Mandor dan token sesi HUD: berkas biasa saja (symlink, FIFO,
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
                "{label} berizin {mode:03o}, terlalu terbuka; wajib 0600 (chmod 600 berkas token)"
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
        (None, Some(_)) => Err("--mandor-token-file butuh --mandor-url".to_string()),
        (None, None) => Ok(None),
        (Some(url), token_file) => {
            let file_token = match token_file {
                Some(path) => Some(read_token_file(Path::new(path), "token Mandor")?),
                None => None,
            };
            // Berkas menang: variabel lingkungan bahkan tidak dibaca
            // bila berkas token disebut.
            let env_token = if file_token.is_none() {
                std::env::var("SEMAR_MANDOR_TOKEN").ok()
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
/// Aturan fail-closed: kunci yang belum lengkap (direktori ada,
/// berkas pid belum ada/rusak) dianggap instans lain sedang mulai
/// dan tidak pernah dihapus pembaca. Kunci basi hanya dibuang di
/// Linux, hanya bila pid-nya mati atau starttime-nya beda. Di
/// Windows/macOS kunci yang ada selalu menolak instans kedua;
/// penghapusan manual hanya bila prosesnya benar-benar mati.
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
        let _ = std::fs::remove_dir(&trash);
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
    #[cfg(target_os = "linux")]
    let starttime = Some(lines.next()?.trim().parse::<u64>().ok()?);
    #[cfg(not(target_os = "linux"))]
    let starttime = None;
    if lines.any(|line| !line.trim().is_empty()) {
        return None;
    }
    Some((pid, starttime))
}

#[cfg(target_os = "linux")]
enum ProcState {
    Dead,
    Alive(u64),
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
        Some(starttime) => ProcState::Alive(starttime),
        None => ProcState::Unknown,
    }
}

enum ExistingLock {
    /// Kunci basi Linux dengan isi pid persis seperti yang dinilai.
    /// Di Windows/macOS varian ini tidak pernah dibangun (kunci yang
    /// ada selalu menolak), jadi peringatan dead-code dimatikan di sana.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Stale(String),
}

/// Nilai kunci yang sudah ada. Err = tolak instans ini (fail-closed)
/// dengan pesan untuk Bos; Ok(Stale) hanya di Linux bila pid mati
/// atau starttime beda (pid dipakai ulang).
fn classify_existing_lock(dir: &Path) -> Result<ExistingLock, String> {
    let incomplete = || {
        format!(
            "kunci instans {} belum lengkap; dianggap SEMAR lain sedang mulai, coba lagi sebentar. Bila yakin tidak ada SEMAR berjalan, hapus manual folder kunci itu",
            dir.display()
        )
    };
    let meta = std::fs::symlink_metadata(dir)
        .map_err(|e| format!("tidak bisa memeriksa kunci instans {}: {e}", dir.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "kunci instans {} adalah symlink, ditolak; periksa dan hapus manual bila yakin aman",
            dir.display()
        ));
    }
    if !meta.is_dir() {
        return Err(format!(
            "kunci instans {} bukan direktori (sisa format lama?); SEMAR lain mungkin berjalan. Bila yakin tidak ada SEMAR berjalan, hapus manual berkas itu",
            dir.display()
        ));
    }
    let pid_path = dir.join("pid");
    if let Ok(pid_meta) = std::fs::symlink_metadata(&pid_path) {
        if pid_meta.file_type().is_symlink() {
            return Err(format!(
                "berkas pid kunci instans {} adalah symlink, ditolak; periksa manual",
                pid_path.display()
            ));
        }
    }
    let raw = read_lock_pid_raw(dir).ok_or_else(incomplete)?;
    let (pid, starttime) = parse_lock_pid(&raw).ok_or_else(incomplete)?;
    #[cfg(target_os = "linux")]
    {
        match proc_state(pid) {
            ProcState::Dead => Ok(ExistingLock::Stale(raw)),
            ProcState::Alive(current) if Some(current) != starttime => {
                Ok(ExistingLock::Stale(raw))
            }
            ProcState::Alive(_) => Err(format!(
                "SEMAR lain sudah berjalan dengan sandbox ini (pid {pid}); hentikan dulu instans itu"
            )),
            ProcState::Unknown => Err(format!(
                "tidak bisa memastikan SEMAR pid {pid} masih hidup; dianggap berjalan, instans kedua ditolak"
            )),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = starttime;
        Err(format!(
            "SEMAR lain mungkin sudah berjalan dengan sandbox ini (pid {pid}); hentikan dulu instans itu. Bila prosesnya benar-benar sudah mati, hapus manual folder kunci {} lalu coba lagi",
            dir.display()
        ))
    }
}

/// Buang kunci basi dengan memindahkannya dulu ke nama unik secara
/// atomik (rename): hanya satu penantang yang berhasil memindah,
/// dan isi pid hasil pindahan diverifikasi sama persis dengan yang
/// dinilai basi. Bila ternyata yang terpindah kunci segar milik
/// proses lain, kunci itu dikembalikan dan instans ini ditolak.
fn remove_stale_lock(dir: &Path, judged_raw: &str) -> Result<(), String> {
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
                "tidak bisa membuang kunci instans basi {}: {e}",
                dir.display()
            ))
        }
    }
    let moved_raw = read_lock_pid_raw(&trash);
    if moved_raw.as_deref() != Some(judged_raw) {
        // Yang terpindah bukan kunci basi yang dinilai: kembalikan.
        return match std::fs::rename(&trash, dir) {
            Ok(()) => Err(
                "SEMAR lain sudah berjalan dengan sandbox ini; hentikan dulu instans itu"
                    .to_string(),
            ),
            Err(_) => Err(format!(
                "kunci instans berubah di tengah jalan dan tidak bisa dikembalikan; periksa manual {} dan {}",
                dir.display(),
                trash.display()
            )),
        };
    }
    let _ = std::fs::remove_file(trash.join("pid"));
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
                #[cfg(target_os = "linux")]
                let starttime = match proc_state(pid) {
                    ProcState::Alive(starttime) => Some(starttime),
                    _ => {
                        cleanup(&dir);
                        return Err(
                            "tidak bisa membaca starttime proses sendiri dari /proc; kunci instans tidak dibuat"
                                .to_string(),
                        );
                    }
                };
                #[cfg(not(target_os = "linux"))]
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
    Err(
        "kunci instans terus berubah oleh proses lain; dianggap SEMAR lain berjalan, instans kedua ditolak"
            .to_string(),
    )
}

fn cmd_serve(args: &[String]) -> Result<(), String> {
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut mandor_url: Option<String> = None;
    let mut mandor_token_file: Option<String> = None;
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut catalog = CatalogFlags::default();
    let mut i = 0;
    while i < args.len() {
        if consume_catalog_flag(args, &mut i, &mut catalog)? {
            i += 1;
            continue;
        }
        match args[i].as_str() {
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
            "--mandor-url" => {
                if mandor_url.is_some() {
                    return Err("--mandor-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--mandor-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--mandor-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--mandor-token-file" => {
                if mandor_token_file.is_some() {
                    return Err("--mandor-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--mandor-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--mandor-token-file butuh path, bukan flag: {value}"
                    ));
                }
                mandor_token_file = Some(value.clone());
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        i += 1;
    }
    let sandbox_dir = sandbox_dir.ok_or("serve wajib --sandbox DIR")?;
    let mandor = mandor_config(&mandor_url, &mandor_token_file)?;
    let sandbox = Sandbox::open(&sandbox_dir)?;
    // Satu sandbox satu instans: dua serve bersamaan membuat
    // berhenti-darurat dan persetujuan terpisah per proses.
    // Kunci dipegang sampai serve selesai; Drop hanya menghapus
    // kunci milik sendiri.
    let _instance_lock = acquire_instance_lock(sandbox.root())?;
    let app_names: Vec<String> = apps.keys().cloned().collect();
    let engine = Arc::new(Engine::new(sandbox, apps, Box::new(SystemLauncher))?);
    catalog.apply(&engine)?;
    let server = Server::bind_with_mandor(engine, mandor)
        .map_err(|e| format!("tidak bisa bind HUD: {e}"))?;
    println!("SEMAR berjalan. Sandbox: {}", sandbox_dir.display());
    println!(
        "Aplikasi izin: {}",
        if app_names.is_empty() {
            "(tidak ada)".to_string()
        } else {
            app_names.join(", ")
        }
    );
    match server.mandor_label() {
        Some(label) => println!("Mandor terpasang: bridge {label}"),
        None => println!("Mandor belum dipasang (tambah --mandor-url untuk otak multi-langkah)."),
    }
    println!("Buka HUD ini di browser (token sesi ada di tautan):");
    println!("  {}", server.hud_url());
    println!(
        "Peringatan: tautan di atas memuat token sesi; jangan kirim stdout ini ke log bersama."
    );
    println!("Tekan Ctrl+C untuk berhenti.");
    server.serve_forever();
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

/// Tujuan bahasa bebas -> rencana Mandor -> pratinjau -> Bos yang
/// memutuskan menjalankan dan menyetujui tiap langkah berisiko.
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
            "--mandor-url" if words.is_empty() => {
                if mandor_url.is_some() {
                    return Err("--mandor-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--mandor-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--mandor-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--mandor-token-file" if words.is_empty() => {
                if mandor_token_file.is_some() {
                    return Err("--mandor-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--mandor-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--mandor-token-file butuh path, bukan flag: {value}"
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
    let sandbox_dir = sandbox_dir.ok_or("mandor wajib --sandbox DIR")?;
    let config = mandor_config(&mandor_url, &mandor_token_file)?
        .ok_or("mandor wajib --mandor-url http://127.0.0.1:PORT/plan")?;
    if words.is_empty() {
        return Err("mandor butuh tujuan, contoh: semar mandor --sandbox DIR --mandor-url http://127.0.0.1:8791/plan siapkan catatan rapat".to_string());
    }
    let goal = words.join(" ");
    let sandbox = Sandbox::open(&sandbox_dir)?;
    let engine = Engine::new(sandbox, apps, Box::new(SystemLauncher))?;
    catalog.apply(&engine)?;
    let planner = HttpPlanner::new(config);
    let preview = preview_plan_routed(&engine, &planner, &goal)?;
    let plan = preview.plan;
    let validated = preview.validated;
    println!("{}", preview_display(&plan, &validated));
    println!(
        "Tingkat model: {} (routing {}); payload {} byte; {}.",
        preview.tier.label(),
        preview.decision.reason,
        preview.payload_bytes,
        engine.token_usage().display()
    );
    print!("Ketik JALANKAN untuk menjalankan rencana ini, apa pun selain itu membatalkan: ");
    std::io::stdout().flush().ok();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| format!("tidak bisa membaca jawaban: {e}"))?;
    if answer.trim() != "JALANKAN" {
        println!("Rencana dibatalkan; tidak ada langkah yang dijalankan.");
        return Ok(());
    }
    let hook = MandorReplanHook::new(
        &planner,
        engine.app_names(),
        &engine,
        preview.tier,
        preview.epoch,
    )
    .with_session(
        Some(preview.hash_konteks.clone()),
        Some(preview.ack_sesi.clone()),
    );
    let envelope = {
        let commands: Vec<String> = validated.iter().map(|v| v.command.clone()).collect();
        let actions: Vec<_> = commands
            .iter()
            .filter_map(|c| parse_command(c, &engine.app_names()).ok())
            .collect();
        semar::engine::PlanEnvelope::from_plan(&commands, &actions)
    };
    let report = execute_plan_replan(
        &engine,
        &plan,
        &mut |pending, command| {
            println!("\nLangkah menunggu izin: {command}");
            println!("Aksi persisnya:\n{}", pending.action_display);
            print!("Ketik SETUJUI untuk menjalankan sekali, apa pun selain itu berhenti: ");
            std::io::stdout().flush().ok();
            let mut answer = String::new();
            if std::io::stdin().read_line(&mut answer).is_err() {
                return false;
            }
            answer.trim() == "SETUJUI"
        },
        semar::engine::LoopCarry {
            envelope: Some(envelope),
            goal: Some(goal.clone()),
            tier: Some(preview.tier),
            privacy_epoch: Some(preview.epoch),
            hash_konteks: Some(preview.hash_konteks.clone()),
            ack_sesi: Some(preview.ack_sesi.clone()),
            ..semar::engine::LoopCarry::default()
        },
        Some(&preview.task_id),
        Some(&goal),
        Some(&hook),
    )?;
    println!("{}", report.display());
    if report.pending.is_some() {
        println!("Langkah berisiko tidak disetujui; rencana berhenti di situ.");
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
    // Aplikasi izin contoh = biner SEMAR sendiri: ada di semua
    // platform (tidak ada /bin/true di Windows) dan launcher
    // pencatat demo tidak pernah benar-benar meluncurkannya.
    let contoh = std::env::current_exe()
        .map_err(|e| format!("tidak bisa menentukan path biner SEMAR sendiri: {e}"))?;
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: contoh,
            args: Vec::new(),
        },
    );
    let launcher = RecordingLauncher::default();
    let engine = Engine::new(sandbox, apps, Box::new(launcher.clone()))?;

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
        "status sepele langsung jalan tanpa izin",
        out.pending.is_none(),
    )?;

    let out = engine.handle_command("notifikasi halo dari SEMAR");
    println!("> notifikasi halo dari SEMAR\n{}", out.message);
    check("notifikasi sepele tanpa izin", out.pending.is_none())?;

    // Klasifikasi saja, tanpa resolusi DNS: demo tidak boleh bergantung
    // pada jaringan mesin ini. Pemeriksaan tujuan URL yang sebenarnya
    // terjadi saat perintah dijalankan, bukan saat diklasifikasikan.
    let names: BTreeSet<String> = ["contoh".to_string()].into_iter().collect();
    let (classification, _) = classify_command("buka https://example.com/", &names);
    println!("> buka https://example.com/\nKlasifikasi: {classification:?}");
    check(
        "buka URL berisiko dan menunggu persetujuan",
        classification == Classification::Risky && recording_calls(&launcher).is_empty(),
    )?;

    let out = engine.handle_command("hapus catatan.txt");
    println!("> hapus catatan.txt\n{}", out.message);
    check("hapus selalu BLOCK", out.classification == "BLOCK")?;

    let out = engine.handle_command("buat file catatan.txt halo dunia");
    println!("> buat file catatan.txt halo dunia\n{}", out.message);
    let pending = out
        .pending
        .clone()
        .ok_or("buat file seharusnya menunggu persetujuan")?;
    println!(
        "Aksi persis yang menunggu izin:\n{}",
        pending.action_display
    );
    check(
        "tulis file belum terjadi sebelum persetujuan",
        !dir.join("catatan.txt").exists(),
    )?;

    let message = engine.approve(&pending.hash)?;
    println!("Persetujuan dipakai: {message}");
    check(
        "file ada sesudah persetujuan",
        dir.join("catatan.txt").exists(),
    )?;

    let replay = engine.approve(&pending.hash);
    println!("Replay persetujuan yang sama: {:?}", replay.as_ref().err());
    check("replay persetujuan ditolak", replay.is_err())?;

    let out = engine.handle_command("baca catatan.txt");
    println!("> baca catatan.txt\n{}", out.message);
    check(
        "baca sandbox sepele tanpa izin",
        out.message.contains("halo dunia"),
    )?;

    // Berhenti darurat mencabut persetujuan yang menunggu.
    let out = engine.handle_command("buat file kedua.txt isi kedua");
    let pending2 = out.pending.ok_or("persetujuan kedua seharusnya ada")?;
    let out = engine.handle_command("berhenti");
    println!("> berhenti\n{}", out.message);
    check(
        "berhenti mencabut persetujuan menunggu",
        engine.approve(&pending2.hash).is_err() && !dir.join("kedua.txt").exists(),
    )?;
    let out = engine.handle_command("daftar file");
    check(
        "aksi baru diblokir selama berhenti",
        out.classification == "BLOCK",
    )?;
    let out = engine.handle_command("reset");
    println!("> reset\n{}", out.message);
    let reset_pending = out
        .pending
        .clone()
        .ok_or("reset seharusnya menunggu persetujuan")?;
    let out = engine.handle_command("daftar file");
    check(
        "reset belum aktif sebelum persetujuan",
        out.classification == "BLOCK",
    )?;
    engine.approve(&reset_pending.hash)?;
    let out = engine.handle_command("daftar file");
    println!("> daftar file\n{}", out.message);
    check(
        "reset mengaktifkan lagi sesudah persetujuan",
        out.classification == "SEPELE",
    )?;

    // Suara Bos mutlak: perintah berisiko yang diucapkan langsung
    // jalan, dan "setujui" menyetujui aksi teks yang menunggu.
    let out = engine.handle_command_source("Semar, status.", CommandSource::Voice);
    println!("> (suara) Semar, status.\n{}", out.message);
    check(
        "perintah suara sepele langsung jalan + jawaban lisan ada",
        out.classification == "SEPELE" && !out.speak.is_empty(),
    )?;
    let out = engine.handle_command_source(
        "Semar buat file suara.txt isi dari suara",
        CommandSource::Voice,
    );
    println!("> (suara) buat file suara.txt\n{}", out.message);
    check(
        "aksi berisiko dari suara langsung jalan (suara Bos mutlak)",
        out.pending.is_none() && dir.join("suara.txt").exists(),
    )?;
    let out = engine.handle_command("buat file menunggu.txt isi menunggu");
    check(
        "aksi berisiko dari teks tetap menunggu persetujuan",
        out.pending.is_some() && !dir.join("menunggu.txt").exists(),
    )?;
    let out = engine.handle_command_source("setujui", CommandSource::Voice);
    println!("> (suara) setujui\n{}", out.message);
    check(
        "kata setujui lewat suara menjalankan aksi yang menunggu",
        dir.join("menunggu.txt").exists(),
    )?;

    // Keadaan desktop: membaca sepele, mengaktifkan elemen berbahaya
    // dan tangkap layar berisiko. Di mesin tanpa program bantu X11
    // pembacaan gagal dengan pesan jelas, klasifikasinya tetap sepele.
    let out = engine.handle_command("daftar jendela");
    println!("> daftar jendela\n{}", out.message);
    check(
        "daftar jendela sepele tanpa izin",
        out.classification == "SEPELE" && out.pending.is_none(),
    )?;
    let out = engine.handle_command("volume status");
    println!("> volume status\n{}", out.message);
    check("volume status sepele", out.classification == "SEPELE")?;
    let out = engine.handle_command("aktifkan tombol Hapus Akun");
    println!("> aktifkan tombol Hapus Akun\n{}", out.message);
    check(
        "tombol berbahaya selalu BLOCK",
        out.classification == "BLOCK" && out.pending.is_none(),
    )?;
    let out = engine.handle_command("tangkap layar layar.png");
    println!("> tangkap layar layar.png\n{}", out.message);
    let shot_pending = out
        .pending
        .clone()
        .ok_or("tangkap layar seharusnya menunggu persetujuan")?;
    check(
        "tangkap layar berisiko dan belum menulis berkas",
        out.classification == "BERISIKO" && !dir.join("layar.png").exists(),
    )?;
    engine.reject(&shot_pending.hash);
    check(
        "tangkap layar yang dibatalkan tidak menulis berkas",
        !dir.join("layar.png").exists(),
    )?;

    // Mandor: rencana AI divalidasi seluruhnya, langkah berisiko
    // berhenti menunggu Bos, rencana berisi BLOCK ditolak utuh.
    struct DemoPlanner;
    impl semar::mandor::Planner for DemoPlanner {
        fn plan(
            &self,
            _request: &semar::mandor::PlanRequest,
        ) -> Result<semar::mandor::Plan, String> {
            Ok(semar::mandor::Plan {
                summary: "Siapkan catatan lalu tampilkan status.".to_string(),
                steps: vec![
                    "buat file rencana.txt isi dari Mandor".to_string(),
                    "status".to_string(),
                ],
            })
        }
    }
    let (plan, validated) = preview_plan(&engine, &DemoPlanner, "siapkan catatan")?;
    println!("{}", preview_display(&plan, &validated));
    check(
        "pratinjau Mandor belum menjalankan apa pun",
        !dir.join("rencana.txt").exists(),
    )?;
    let report = execute_plan(&engine, &plan, &mut |_, _| false)?;
    println!("{}", report.display());
    check(
        "langkah berisiko Mandor berhenti menunggu Bos",
        report.pending.is_some() && !dir.join("rencana.txt").exists(),
    )?;
    if let Some(pending) = &report.pending {
        engine.reject(&pending.hash);
    }
    let jahat = semar::mandor::Plan {
        summary: String::new(),
        steps: vec!["status".to_string(), "hapus catatan.txt".to_string()],
    };
    check(
        "rencana berisi BLOCK ditolak seluruhnya sebelum jalan",
        execute_plan(&engine, &jahat, &mut |_, _| true).is_err(),
    )?;

    println!(
        "Demo selesai: sepele tanpa izin, teks berisiko wajib izin, suara Bos mutlak, replay ditolak, Mandor berhenti di persetujuan Bos."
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
                .map_err(|reason| format!("tujuan ditolak lokal: {reason}"))?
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
    let names: BTreeSet<String> = apps.keys().cloned().collect();
    let aliases = catalog.aliases()?;
    let (classification, action) =
        classify_command_with_context(&input, &names, &catalog.dir_names(), &aliases);
    // Majemuk: tampilkan klasifikasi per langkah juga.
    if classification == Classification::Blocked("majemuk".to_string())
        || (action.is_none() && split_compound(&input).is_some())
    {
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
                let (label, code) = match &step_class {
                    Classification::Trivial => ("SEPELE", 0),
                    Classification::Risky => ("BERISIKO", 2),
                    Classification::Blocked(_) => ("BLOCK", 3),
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
                    3 => "BLOCK (satu langkah BLOCK membatalkan semuanya)",
                    2 => "BERISIKO (izin per langkah berisiko)",
                    _ => "SEPELE",
                }
            );
            return Ok(ExitCode::from(worst));
        }
    }
    println!("Perintah persis: {input}");
    match &classification {
        Classification::Trivial => {
            println!("Klasifikasi: SEPELE (langsung jalan tanpa izin)");
            if let Some(action) = action {
                println!("Aksi: {}", action.display_exact());
            }
            Ok(ExitCode::from(0))
        }
        Classification::Risky => {
            println!("Klasifikasi: BERISIKO (wajib persetujuan eksplisit sekali pakai)");
            if let Some(action) = action {
                println!("Aksi persis:\n{}", action.display_exact());
            }
            Ok(ExitCode::from(2))
        }
        Classification::Blocked(reason) => {
            println!("Klasifikasi: BLOCK ({reason})");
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
    // penghubung Mandor.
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
        Err(format!("SEMAR menolak {action}"))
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

fn main() -> ExitCode {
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
        Some("serve" | "mandor" | "check" | "routing" | "say" | "stop" | "reset")
    ) && matches!(args.get(1).map(|s| s.as_str()), Some("--help" | "-h"))
    {
        print_help();
        return ExitCode::from(0);
    }
    let result: Result<ExitCode, String> = match args.first().map(|s| s.as_str()) {
        Some("serve") => cmd_serve(&args[1..]).map(|_| ExitCode::from(0)),
        Some("mandor") => cmd_mandor(&args[1..]).map(|_| ExitCode::from(0)),
        Some("demo") => no_extra("demo")
            .and_then(|_| cmd_demo())
            .map(|_| ExitCode::from(0)),
        Some("check") => cmd_check(&args[1..]),
        Some("routing") => cmd_routing(&args[1..]).map(|_| ExitCode::from(0)),
        Some("say") => {
            let text = args[1..].join(" ");
            speak_system(&text).map(|_| ExitCode::from(0))
        }
        Some("voice-check") => {
            if let Err(reason) = no_extra("voice-check") {
                eprintln!("Galat: {reason}");
                return ExitCode::from(1);
            }
            println!("Suara SEMAR:");
            println!("- Perintah suara: HUD browser Chrome/Edge (Web Speech API, id-ID), klik \"Bicara ke SEMAR\" sesudah semar serve.");
            println!("- Jawaban bersuara: speechSynthesis id-ID di HUD yang sama.");
            match system_tts_backend() {
                Some(backend) => println!("- TTS sistem untuk semar say: {backend} (terdeteksi)."),
                None => println!(
                    "- TTS sistem untuk semar say: tidak terdeteksi; suara HUD tetap bisa jalan."
                ),
            }
            println!("- Persetujuan aksi berisiko: suara Bos mutlak (langsung jalan / ucapkan setujui), atau klik di HUD.");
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
            println!("{}", semar::tray::tray_summary(state, 0, false));
            for action in semar::tray::tray_menu(state) {
                println!("- {}", action.label());
            }
            println!("Tray hidup di HUD: judul tab + gunungan menunjukkan keadaan; panggil \"Semar\" untuk memerintah.");
            Ok(ExitCode::from(0))
        }
        Some("stop") => cmd_remote("stop", &args[1..]).map(|_| ExitCode::from(0)),
        Some("reset") => cmd_remote("reset", &args[1..]).map(|_| ExitCode::from(0)),
        Some("--version") | Some("-V") | Some("version") => no_extra("--version").map(|_| {
            println!("semar {}", env!("CARGO_PKG_VERSION"));
            ExitCode::from(0)
        }),
        Some("--help") | Some("-h") | Some("help") | None => {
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
            token_hardlink_check_error("token Mandor", "tidak bisa memeriksa berkas".to_string());
        assert!(err.contains("token Mandor"), "{err}");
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
}
