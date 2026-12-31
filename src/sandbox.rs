//! Sandbox satu folder: semua baca/tulis file hanya di dalam folder ini.

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::command::is_invisible_format;

pub const MAX_READ_BYTES: u64 = 64 * 1024;
pub const MAX_WRITE_BYTES: usize = 16 * 1024;
pub const MAX_LIST_ENTRIES: usize = 200;
pub const MAX_PATH_BYTES: usize = 512;
pub const AUDIT_FILE_NAME: &str = ".semar-audit.log";

/// Flag `open()` berbeda antar arsitektur/OS. Nilai yang salah diam-diam
/// mematikan O_NOFOLLOW, jadi platform tak dikenal gagal saat build.
#[cfg(unix)]
pub(crate) mod oflags {
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
    ))]
    mod os {
        pub const NONBLOCK: i32 = 0o4000;
        pub const CREAT: i32 = 0o100;
        pub const EXCL: i32 = 0o200;
        pub const DIRECTORY: i32 = 0o200000;
        pub const NOFOLLOW: i32 = 0o400000;
        pub const CLOEXEC: i32 = 0o2000000;
    }
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    mod os {
        pub const NONBLOCK: i32 = 0o4000;
        pub const CREAT: i32 = 0o100;
        pub const EXCL: i32 = 0o200;
        pub const DIRECTORY: i32 = 0o40000;
        pub const NOFOLLOW: i32 = 0o100000;
        pub const CLOEXEC: i32 = 0o2000000;
    }
    #[cfg(target_os = "macos")]
    mod os {
        pub const NONBLOCK: i32 = 0x4;
        pub const CREAT: i32 = 0x200;
        pub const EXCL: i32 = 0x800;
        pub const DIRECTORY: i32 = 0x0010_0000;
        pub const NOFOLLOW: i32 = 0x100;
        pub const CLOEXEC: i32 = 0x0100_0000;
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
    pub const RDONLY: i32 = 0;
    pub const WRONLY: i32 = 1;
    pub use os::*;
}

/// Validasi sintaksis path relatif di dalam sandbox.
/// Menolak: kosong, absolut, `..`, NUL/karakter kontrol, backslash,
/// dan nama berkas audit. Mengembalikan path relatif ternormalisasi.
pub fn validate_relative_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err("path kosong".to_string());
    }
    if raw.len() > MAX_PATH_BYTES {
        return Err("path terlalu panjang".to_string());
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err("path mengandung karakter kontrol".to_string());
    }
    if raw.contains('\\') {
        return Err("path mengandung backslash".to_string());
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err("path absolut ditolak".to_string());
    }
    // Pola drive Windows seperti "C:..." juga ditolak walau di Unix.
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err("path absolut ditolak".to_string());
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let name = part.to_string_lossy();
                validate_component(&name)?;
                out.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir => return Err("path mengandung .. ditolak".to_string()),
            Component::RootDir | Component::Prefix(_) => {
                return Err("path absolut ditolak".to_string())
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err("path kosong".to_string());
    }
    Ok(out)
}

/// Satu komponen path harus aman di semua platform target, termasuk
/// Windows/macOS yang filesystem-nya tidak peka kapital: nama audit
/// dalam kapital apa pun, aliran data alternatif NTFS (`:`), nama
/// cadangan Windows, dan titik/spasi di akhir komponen ditolak.
fn validate_component(name: &str) -> Result<(), String> {
    if name.len() > 255 {
        return Err("nama berkas terlalu panjang".to_string());
    }
    if name.chars().any(is_invisible_format) {
        return Err("path mengandung karakter tak terlihat".to_string());
    }
    if name.contains(':') {
        return Err("path mengandung ':' (aliran data alternatif) ditolak".to_string());
    }
    // Karakter ilegal Windows: gagal membingungkan di sana dan
    // menciptakan berkas tak portabel di Unix.
    if name
        .chars()
        .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err("path mengandung karakter ilegal Windows ditolak".to_string());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("komponen path berakhir titik/spasi ditolak".to_string());
    }
    // Filesystem tak peka kapital melipat huruf non-ASCII ('ſ' = 's'),
    // jadi nama tersembunyi wajib ASCII.
    if name.starts_with('.') && !name.is_ascii() {
        return Err("nama tersembunyi non-ASCII ditolak".to_string());
    }
    let lower = name.to_ascii_lowercase();
    // Semua berkas internal SEMAR (.semar-*), sama seperti list().
    if lower.starts_with(".semar-") {
        return Err("berkas internal SEMAR tidak boleh diakses lewat perintah".to_string());
    }
    // Nama pendek 8.3 Windows ("SEMAR-~1.LOG") melewati cek nama audit.
    if name
        .as_bytes()
        .windows(2)
        .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
    {
        return Err("nama pendek 8.3 ('~angka') ditolak".to_string());
    }
    let stem = lower.split('.').next().unwrap_or("").trim_end();
    const RESERVED: &[&str] = &[
        "con",
        "prn",
        "aux",
        "nul",
        "com1",
        "com2",
        "com3",
        "com4",
        "com5",
        "com6",
        "com7",
        "com8",
        "com9",
        "com\u{b9}",
        "com\u{b2}",
        "com\u{b3}",
        "lpt\u{b9}",
        "lpt\u{b2}",
        "lpt\u{b3}",
        "conin$",
        "conout$",
        "clock$",
        "com0",
        "lpt0",
        "lpt1",
        "lpt2",
        "lpt3",
        "lpt4",
        "lpt5",
        "lpt6",
        "lpt7",
        "lpt8",
        "lpt9",
    ];
    if RESERVED.contains(&stem) {
        return Err("nama berkas cadangan Windows ditolak".to_string());
    }
    Ok(())
}

/// Tolak berkas hardlink pada platform non-Unix (Windows NTFS):
/// hardlink di dalam sandbox bisa menunjuk berkas di luar sandbox.
/// Di Unix cek nlink dilakukan pemanggil lewat metadata handle.
/// Publik supaya binary (pembaca berkas token di Windows) memakai
/// pemeriksaan yang sama persis, bukan salinannya.
#[cfg(not(unix))]
pub fn reject_hardlink(file: &fs::File) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[repr(C)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        #[repr(C)]
        struct ByHandleFileInformation {
            attributes: u32,
            creation: FileTime,
            access: FileTime,
            write: FileTime,
            volume_serial: u32,
            size_high: u32,
            size_low: u32,
            number_of_links: u32,
            file_index_high: u32,
            file_index_low: u32,
        }
        // Ukuran persis BY_HANDLE_FILE_INFORMATION Win32; bila tata
        // letaknya berubah, build Windows gagal di sini, bukan diam.
        const _: () = assert!(std::mem::size_of::<FileTime>() == 8);
        const _: () = assert!(std::mem::size_of::<ByHandleFileInformation>() == 52);
        #[link(name = "kernel32")]
        extern "system" {
            fn GetFileInformationByHandle(
                handle: *mut std::ffi::c_void,
                info: *mut ByHandleFileInformation,
            ) -> i32;
        }
        let mut info = ByHandleFileInformation {
            attributes: 0,
            creation: FileTime { low: 0, high: 0 },
            access: FileTime { low: 0, high: 0 },
            write: FileTime { low: 0, high: 0 },
            volume_serial: 0,
            size_high: 0,
            size_low: 0,
            number_of_links: 0,
            file_index_high: 0,
            file_index_low: 0,
        };
        // SAFETY: handle milik `file` yang masih hidup selama
        // panggilan, dan `info` buffer repr(C) seukuran struktur
        // Win32 yang hanya ditulis API ini selama panggilan.
        #[allow(unsafe_code)]
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
        if ok == 0 {
            return Err("tidak bisa memeriksa berkas".to_string());
        }
        if info.number_of_links > 1 {
            return Err("berkas hardlink ditolak".to_string());
        }
    }
    #[cfg(not(windows))]
    let _ = file;
    Ok(())
}

/// Apakah path akhir Windows berada di dalam root, sesudah
/// menyamakan bentuk verbatim (`\\?\C:\...`, `\\?\UNC\server\share`)
/// dengan root kanonik dan membandingkan per komponen tanpa peka
/// kapital. Murni dan teruji di semua platform: bentuk verbatim
/// yang tidak disamakan membuat setiap berkas sah ditolak.
pub fn windows_path_inside_root(final_path: &str, root: &str) -> bool {
    fn components(path: &str) -> Vec<String> {
        let mut text = path.replace('/', "\\");
        let lower = text.to_ascii_lowercase();
        if lower.starts_with(r"\\?\unc\") {
            text = format!(r"\\{}", &text[8..]);
        } else if lower.starts_with(r"\\?\") || lower.starts_with(r"\\.\") {
            text = text[4..].to_string();
        }
        text.split('\\')
            .filter(|part| !part.is_empty())
            .map(|part| part.to_lowercase())
            .collect()
    }
    let final_components = components(final_path);
    let root_components = components(root);
    !root_components.is_empty()
        && final_components.len() >= root_components.len()
        && final_components[..root_components.len()] == root_components[..]
}

/// Windows: path akhir dari handle yang benar-benar terbuka harus di
/// dalam root sandbox. Menutup celah tukar komponen antara cek path
/// dan open() (junction folder induk) sebelum isi dibaca/ditulis.
#[cfg(windows)]
pub(crate) fn verify_handle_inside_root(file: &fs::File, root: &Path) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: *mut std::ffi::c_void,
            path: *mut u16,
            len: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buf = vec![0u16; 1024];
    let written = loop {
        // SAFETY: handle milik `file` yang masih hidup, buffer u16
        // sepanjang yang dinyatakan ke API, dan hasil tulis hanya
        // dipercaya bila panjang kembaliannya di dalam buffer.
        #[allow(unsafe_code)]
        let written = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 0)
        };
        if written == 0 {
            return Err("tidak bisa memeriksa path berkas".to_string());
        }
        if (written as usize) < buf.len() {
            break written;
        }
        // Path panjang: API mengembalikan ukuran yang dibutuhkan.
        if written as usize > 32_768 {
            return Err("path berkas terlalu panjang untuk diperiksa".to_string());
        }
        buf = vec![0u16; written as usize + 1];
    };
    buf.truncate(written as usize);
    let final_path = String::from_utf16_lossy(&buf);
    if windows_path_inside_root(&final_path, &root.to_string_lossy()) {
        Ok(())
    } else {
        Err("path keluar dari sandbox".to_string())
    }
}

#[cfg(all(not(unix), not(windows)))]
pub(crate) fn verify_handle_inside_root(_file: &fs::File, _root: &Path) -> Result<(), String> {
    Ok(())
}

/// Bunuh grup proses Unix (anak + cucu latar shell) dengan
/// SIGKILL ke -pid pemimpin grupnya.
#[cfg(unix)]
pub(crate) fn kill_process_group(pid: u32) {
    #[link(name = "c")]
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // SAFETY: pid adalah anak yang baru di-spawn sebagai pemimpin
    // grup prosesnya sendiri; sinyal hanya ke grup itu.
    #[allow(unsafe_code)]
    unsafe {
        let _ = kill(-(pid as i32), SIGKILL);
    }
}

/// Apakah masih ada anggota grup proses `pid` yang hidup?
/// Sinyal 0 tidak mengirim apa pun, hanya memeriksa keberadaan:
/// 0 = ada anggota, EPERM = ada tetapi bukan milik kita, ESRCH =
/// grup kosong. Dipakai sesudah shell langsung keluar untuk
/// membedakan "proses latar masih memegang pipa keluaran" dari
/// "EOF pasti datang, thread pembaca hanya belum terjadwal" —
/// tanpa ini pengumpul keluaran menebak dengan tenggat diam dan
/// di mesin terbebani menyatakan keluaran normal tidak lengkap.
#[cfg(unix)]
pub(crate) fn process_group_alive(pid: u32) -> bool {
    #[link(name = "c")]
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    // SAFETY: sinyal 0 ke grup anak yang baru di-spawn sebagai
    // pemimpin grupnya sendiri; tidak ada sinyal yang terkirim.
    #[allow(unsafe_code)]
    let hasil = unsafe { kill(-(pid as i32), 0) };
    if hasil == 0 {
        return true;
    }
    // EPERM (1) berarti grup ada; ESRCH (3) berarti kosong.
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

#[derive(Debug, Clone)]
pub struct Sandbox {
    root: PathBuf, // sudah dikanonikalisasi
    /// Identitas folder root saat dibuka (dev, ino) di Unix: root
    /// yang di-rename lalu diganti folder lain terdeteksi, bukan
    /// diam-diam berpindah pohon.
    #[cfg(unix)]
    root_id: (u64, u64),
}

impl Sandbox {
    /// Buka (buat bila belum ada) folder sandbox lalu kanonikalisasi.
    pub fn open(dir: &Path) -> Result<Self, String> {
        // Root sandbox tidak boleh symlink: targetnya bisa folder
        // lain yang tidak dimaksud pemilik.
        #[cfg(unix)]
        let mut created = false;
        match fs::symlink_metadata(dir) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("folder sandbox tidak boleh berupa symlink".to_string());
                }
                if !meta.is_dir() {
                    return Err("sandbox bukan folder".to_string());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                #[cfg(unix)]
                {
                    created = true;
                    // Lahir 0o700 sejak awal, tanpa jendela umask.
                    use std::os::unix::fs::DirBuilderExt;
                    fs::DirBuilder::new()
                        .recursive(true)
                        .mode(0o700)
                        .create(dir)
                        .map_err(|e| format!("tidak bisa membuat folder sandbox: {e}"))?;
                }
                #[cfg(not(unix))]
                fs::create_dir_all(dir)
                    .map_err(|e| format!("tidak bisa membuat folder sandbox: {e}"))?;
            }
            Err(e) => {
                return Err(format!("tidak bisa memeriksa folder sandbox: {e}"));
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if created {
                fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
                    .map_err(|e| format!("tidak bisa mengunci izin folder sandbox: {e}"))?;
            } else if let Ok(meta) = fs::metadata(dir) {
                // Folder yang sudah ada tidak diubah izinnya diam-diam
                // (salah ketik ke folder rumah tidak boleh chmod rumah);
                // cukup peringatkan bila terlalu terbuka.
                if meta.permissions().mode() & 0o077 != 0 {
                    eprintln!(
                        "Peringatan: folder sandbox {} bisa diakses pengguna lain; pertimbangkan chmod 700.",
                        dir.display()
                    );
                }
            }
        }
        let root =
            fs::canonicalize(dir).map_err(|e| format!("tidak bisa membuka folder sandbox: {e}"))?;
        if !root.is_dir() {
            return Err("sandbox bukan folder".to_string());
        }
        #[cfg(windows)]
        {
            // Junction/mount point sebagai root ditolak eksplisit,
            // bukan hanya symlink.
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
            if let Ok(meta) = fs::symlink_metadata(dir) {
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return Err(
                        "folder sandbox tidak boleh berupa junction/reparse point".to_string()
                    );
                }
            }
        }
        #[cfg(unix)]
        let root_id = {
            use std::os::unix::fs::MetadataExt;
            let meta = fs::metadata(&root)
                .map_err(|e| format!("tidak bisa membuka folder sandbox: {e}"))?;
            (meta.dev(), meta.ino())
        };
        Ok(Self {
            root,
            #[cfg(unix)]
            root_id,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Root yang sama persis dengan saat dibuka: folder root yang
    /// di-rename lalu diganti symlink/folder lain di nama yang sama
    /// ditolak di semua jalur path (list/catatan/rename/audit/
    /// memori), bukan hanya jalur openat Unix.
    pub(crate) fn verify_root_identity(&self) -> Result<(), String> {
        let meta = fs::symlink_metadata(&self.root)
            .map_err(|_| "folder sandbox berubah sejak dibuka, ditolak".to_string())?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("folder sandbox berubah sejak dibuka, ditolak".to_string());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err("folder sandbox berubah sejak dibuka, ditolak".to_string());
            }
            let canonical = fs::canonicalize(&self.root)
                .map_err(|_| "folder sandbox berubah sejak dibuka, ditolak".to_string())?;
            if !windows_path_inside_root(&canonical.to_string_lossy(), &self.root.to_string_lossy())
                || !windows_path_inside_root(
                    &self.root.to_string_lossy(),
                    &canonical.to_string_lossy(),
                )
            {
                return Err("folder sandbox berubah sejak dibuka, ditolak".to_string());
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (meta.dev(), meta.ino()) != self.root_id {
                return Err("folder sandbox berubah sejak dibuka, ditolak".to_string());
            }
        }
        Ok(())
    }

    pub fn audit_path(&self) -> PathBuf {
        self.root.join(AUDIT_FILE_NAME)
    }

    /// Periksa tidak ada komponen symlink dari root sampai `rel`
    /// (komponen terakhir boleh belum ada bila `last_may_be_missing`).
    fn check_no_symlink_components(
        &self,
        rel: &Path,
        last_may_be_missing: bool,
    ) -> Result<(), String> {
        self.verify_root_identity()?;
        let parts: Vec<_> = rel.components().collect();
        let mut current = self.root.clone();
        for (i, part) in parts.iter().enumerate() {
            current.push(part.as_os_str());
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err("path melewati symlink, ditolak".to_string());
                    }
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
                        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                            return Err("path melewati junction/reparse point, ditolak".to_string());
                        }
                    }
                }
                Err(_) => {
                    if last_may_be_missing && i == parts.len() - 1 {
                        return Ok(());
                    }
                    return Err("path tidak ditemukan".to_string());
                }
            }
        }
        Ok(())
    }

    /// Selesaikan path yang harus sudah ada, dengan containment kanonik.
    fn resolve_existing(&self, rel: &Path) -> Result<PathBuf, String> {
        self.check_no_symlink_components(rel, false)?;
        let joined = self.root.join(rel);
        let canonical =
            fs::canonicalize(&joined).map_err(|_| "path tidak ditemukan".to_string())?;
        if !canonical.starts_with(&self.root) {
            return Err("path keluar dari sandbox".to_string());
        }
        Ok(canonical)
    }

    /// Daftar isi tingkat atas sandbox (nama saja, terurut, terbatas).
    pub fn list(&self) -> Result<Vec<String>, String> {
        self.verify_root_identity()?;
        let entries =
            fs::read_dir(&self.root).map_err(|e| format!("tidak bisa membaca sandbox: {e}"))?;
        let mut names = Vec::new();
        let mut scanned = 0usize;
        for entry in entries {
            scanned += 1;
            if scanned > 100_000 {
                break;
            }
            let entry = entry.map_err(|e| format!("tidak bisa membaca sandbox: {e}"))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            // Semua berkas internal SEMAR (.semar-*) tidak tampil.
            if name.to_ascii_lowercase().starts_with(".semar-") {
                continue;
            }
            let kind = match entry.file_type() {
                Ok(t) if t.is_dir() => "folder",
                Ok(t) if t.is_symlink() => "symlink",
                _ => "file",
            };
            names.push(format!("{kind} {name}"));
            if names.len() >= 2000 {
                break;
            }
        }
        names.sort();
        names.truncate(MAX_LIST_ENTRIES);
        Ok(names)
    }

    /// Baca berkas teks di dalam sandbox, terbatas ukurannya.
    pub fn read_file(&self, rel: &Path) -> Result<String, String> {
        // Pertahanan berlapis: jalur Unix openat per komponen tidak
        // boleh menerima ".." atau path absolut dari pemanggil mana pun.
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        #[cfg(unix)]
        let result = self.read_file_unix(&rel);
        #[cfg(not(unix))]
        let result = self.read_file_path(&rel);
        result
    }

    #[cfg(not(unix))]
    fn read_file_path(&self, rel: &Path) -> Result<String, String> {
        let path = self.resolve_existing(rel)?;
        let mut file =
            fs::File::open(&path).map_err(|e| format!("tidak bisa membuka berkas: {e}"))?;
        // Metadata dari handle yang sama dengan yang dibaca, bukan path.
        let meta = file
            .metadata()
            .map_err(|e| format!("tidak bisa membaca berkas: {e}"))?;
        if !meta.is_file() {
            return Err("bukan berkas biasa".to_string());
        }
        reject_hardlink(&file)?;
        verify_handle_inside_root(&file, &self.root)?;
        if meta.len() > MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {MAX_READ_BYTES} byte)"
            ));
        }
        let mut buf = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_READ_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("tidak bisa membaca berkas: {e}"))?;
        if buf.len() as u64 > MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {MAX_READ_BYTES} byte)"
            ));
        }
        String::from_utf8(buf).map_err(|_| "berkas bukan teks UTF-8".to_string())
    }

    /// Periksa prasyarat membuat berkas baru (tanpa menulis apa pun):
    /// folder induk ada di dalam sandbox tanpa symlink, target belum ada.
    pub fn check_create(&self, rel: &Path) -> Result<PathBuf, String> {
        // API langsung sama ketatnya dengan parser perintah.
        let validated = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        let rel = validated.as_path();
        if let Some(parent) = rel.parent() {
            if !parent.as_os_str().is_empty() {
                let parent_path = self.resolve_existing(parent)?;
                if !parent_path.is_dir() {
                    return Err("folder induk bukan folder".to_string());
                }
            }
        }
        self.check_no_symlink_components(rel, true)?;
        let target = self.root.join(rel);
        if fs::symlink_metadata(&target).is_ok() {
            return Err("berkas sudah ada, tidak ditimpa".to_string());
        }
        Ok(validated)
    }

    /// Buat berkas baru (tidak pernah menimpa). Pemeriksaan diulang tepat
    /// sebelum menulis; `create_new` membuat symlink di komponen terakhir
    /// gagal dibuka. Sisa risiko TOCTOU pada folder induk dicatat di README.
    pub fn create_file(&self, rel: &Path, content: &str) -> Result<usize, String> {
        if content.len() > MAX_WRITE_BYTES {
            return Err(format!("isi terlalu besar (batas {MAX_WRITE_BYTES} byte)"));
        }
        #[cfg(unix)]
        let result = self.create_file_unix(rel, content);
        #[cfg(not(unix))]
        let result = self.create_file_path(rel, content);
        result
    }

    #[cfg(not(unix))]
    fn create_file_path(&self, rel: &Path, content: &str) -> Result<usize, String> {
        if content.len() > MAX_WRITE_BYTES {
            return Err(format!("isi terlalu besar (batas {MAX_WRITE_BYTES} byte)"));
        }
        let rel = self.check_create(rel)?;
        let target = self.root.join(&rel);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&target)
            .map_err(|e| format!("tidak bisa membuat berkas: {e}"))?;
        verify_handle_inside_root(&file, &self.root)?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
        file.flush()
            .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
        Ok(content.len())
    }

    /// Buka path bertingkat per komponen dengan openat + O_NOFOLLOW:
    /// komponen yang ditukar jadi symlink di tengah jalan tidak bisa
    /// mengalihkan baca/tulis ke luar sandbox (anti TOCTOU).
    #[cfg(unix)]
    fn open_components(&self, rel: &Path, create: bool) -> Result<std::fs::File, String> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::io::FromRawFd;

        use self::oflags::{
            CLOEXEC as O_CLOEXEC, CREAT as O_CREAT, DIRECTORY as O_DIRECTORY, EXCL as O_EXCL,
            NOFOLLOW as O_NOFOLLOW, NONBLOCK as O_NONBLOCK, RDONLY as O_RDONLY, WRONLY as O_WRONLY,
        };

        extern "C" {
            fn open(path: *const std::ffi::c_char, flags: i32, ...) -> i32;
            fn openat(dir_fd: i32, path: *const std::ffi::c_char, flags: i32, ...) -> i32;
            fn close(fd: i32) -> i32;
        }

        let root_c = CString::new(self.root.as_os_str().as_bytes())
            .map_err(|_| "path sandbox tidak valid".to_string())?;
        // SAFETY: `root_c` CString ber-NUL yang hidup selama
        // panggilan; flag open adalah konstanta terverifikasi per
        // platform di modul oflags, tanpa argumen mode karena
        // O_CREAT tidak dipakai di sini.
        #[allow(unsafe_code)]
        let mut dir_fd = unsafe {
            open(
                root_c.as_ptr(),
                O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC,
            )
        };
        if dir_fd < 0 {
            return Err("folder sandbox tidak bisa dibuka aman".to_string());
        }
        // Identitas root harus sama dengan saat Sandbox dibuka:
        // folder yang diganti di tengah jalan ditolak.
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: `dir_fd` fd sah hasil open di atas dan belum
            // ditutup; ManuallyDrop memastikan File pinjaman ini
            // tidak menutupnya, kepemilikan tetap di `dir_fd`.
            #[allow(unsafe_code)]
            let borrowed =
                std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(dir_fd) });
            match borrowed.metadata() {
                Ok(meta) if (meta.dev(), meta.ino()) == self.root_id => {}
                _ => {
                    // SAFETY: `dir_fd` fd sah yang belum ditutup dan
                    // tidak dipakai lagi sesudah cabang ini kembali.
                    #[allow(unsafe_code)]
                    unsafe {
                        close(dir_fd);
                    }
                    return Err("folder sandbox berubah sejak dibuka, ditolak".to_string());
                }
            }
        }
        let parts: Vec<_> = rel.components().collect();
        let mut result: Result<std::fs::File, String> = Err("path kosong".to_string());
        for (index, part) in parts.iter().enumerate() {
            let last = index == parts.len() - 1;
            let name_c = match CString::new(part.as_os_str().as_bytes()) {
                Ok(name) => name,
                Err(_) => {
                    result = Err("path tidak valid".to_string());
                    break;
                }
            };
            let flags = if last {
                if create {
                    O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC
                } else {
                    O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC
                }
            } else {
                O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
            };
            // SAFETY: `dir_fd` fd direktori sah, `name_c` CString
            // ber-NUL yang hidup selama panggilan; argumen mode
            // 0o600 hanya diteruskan bersama O_CREAT, sesuai ABI
            // variadik openat.
            #[allow(unsafe_code)]
            let fd = unsafe {
                if create && last {
                    openat(dir_fd, name_c.as_ptr(), flags, 0o600u32)
                } else {
                    openat(dir_fd, name_c.as_ptr(), flags)
                }
            };
            if fd < 0 {
                result = Err(if create && last {
                    "berkas sudah ada atau folder induk tidak valid, tidak ditimpa".to_string()
                } else {
                    "path tidak ditemukan atau melewati symlink, ditolak".to_string()
                });
                break;
            }
            if last {
                // SAFETY: `fd` baru hasil openat yang berhasil dan
                // belum dimiliki siapa pun; File mengambil alih
                // kepemilikan dan menutupnya tepat sekali.
                #[allow(unsafe_code)]
                let file = unsafe { std::fs::File::from_raw_fd(fd) };
                result = Ok(file);
            } else {
                // SAFETY: `dir_fd` fd direktori induk sah yang
                // digantikan `fd`; tidak dipakai lagi sesudah ini.
                #[allow(unsafe_code)]
                unsafe {
                    close(dir_fd);
                }
                dir_fd = fd;
            }
        }
        // SAFETY: `dir_fd` fd sah terakhir yang masih dimiliki
        // fungsi ini (fd berkas hasil sudah berpindah ke `result`
        // bila ada); ditutup tepat sekali di sini.
        #[allow(unsafe_code)]
        unsafe {
            close(dir_fd);
        }
        result
    }

    #[cfg(unix)]
    fn read_file_unix(&self, rel: &Path) -> Result<String, String> {
        use std::os::unix::fs::MetadataExt;
        let mut file = self.open_components(rel, false)?;
        let meta = file
            .metadata()
            .map_err(|e| format!("tidak bisa membaca berkas: {e}"))?;
        if !meta.is_file() {
            return Err("bukan berkas biasa".to_string());
        }
        if meta.nlink() > 1 {
            return Err("berkas hardlink ditolak".to_string());
        }
        if meta.len() > MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {MAX_READ_BYTES} byte)"
            ));
        }
        let mut buf = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_READ_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("tidak bisa membaca berkas: {e}"))?;
        if buf.len() as u64 > MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {MAX_READ_BYTES} byte)"
            ));
        }
        String::from_utf8(buf).map_err(|_| "berkas bukan teks UTF-8".to_string())
    }

    /// Buat berkas biner baru (mis. tangkapan layar PNG), tidak pernah
    /// menimpa, dengan batas ukuran eksplisit dari pemanggil.
    pub fn create_bytes(
        &self,
        rel: &Path,
        bytes: &[u8],
        max_bytes: usize,
    ) -> Result<usize, String> {
        if bytes.len() > max_bytes {
            return Err(format!("isi terlalu besar (batas {max_bytes} byte)"));
        }
        let rel = self.check_create(rel)?;
        #[cfg(unix)]
        {
            let mut file = self.open_components(&rel, true)?;
            file.write_all(bytes)
                .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
            file.flush()
                .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
            Ok(bytes.len())
        }
        #[cfg(not(unix))]
        {
            let target = self.root.join(&rel);
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            let mut file = options
                .open(&target)
                .map_err(|e| format!("tidak bisa membuat berkas: {e}"))?;
            verify_handle_inside_root(&file, &self.root)?;
            file.write_all(bytes)
                .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
            file.flush()
                .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
            Ok(bytes.len())
        }
    }

    /// Ukuran berkas di sandbox, untuk verifikasi sesudah menulis.
    pub fn file_len(&self, rel: &Path) -> Result<u64, String> {
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        #[cfg(unix)]
        let file = self.open_components(&rel, false)?;
        #[cfg(not(unix))]
        let file = {
            let path = self.resolve_existing(&rel)?;
            fs::File::open(&path).map_err(|e| format!("tidak bisa membuka berkas: {e}"))?
        };
        let meta = file
            .metadata()
            .map_err(|e| format!("tidak bisa membaca berkas: {e}"))?;
        if !meta.is_file() {
            return Err("bukan berkas biasa".to_string());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err("berkas hardlink ditolak".to_string());
            }
        }
        #[cfg(not(unix))]
        {
            reject_hardlink(&file)?;
            verify_handle_inside_root(&file, &self.root)?;
        }
        Ok(meta.len())
    }

    /// Identitas berkas biasa di sandbox untuk ikatan rename:
    /// ukuran, waktu ubah, dan dev+inode di Unix. Symlink,
    /// hardlink, folder, dan berkas internal ditolak.
    pub fn file_bound(&self, rel: &Path) -> Result<crate::catalog::FileBound, String> {
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        self.check_no_symlink_components(&rel, false)?;
        let path = self.root.join(&rel);
        let meta =
            fs::symlink_metadata(&path).map_err(|_| "berkas sumber tidak ditemukan".to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas sumber wajib berkas biasa, bukan symlink/folder".to_string());
        }
        #[cfg(unix)]
        let dev_ino = {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err("berkas hardlink ditolak".to_string());
            }
            Some((meta.dev(), meta.ino()))
        };
        #[cfg(not(unix))]
        let dev_ino = {
            let file = fs::File::open(&path)
                .map_err(|e| format!("berkas sumber tidak bisa dibuka: {e}"))?;
            reject_hardlink(&file)?;
            verify_handle_inside_root(&file, &self.root)?;
            None
        };
        Ok(crate::catalog::FileBound {
            len: meta.len(),
            modified_ns: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos()),
            dev_ino,
        })
    }

    /// Periksa prasyarat rename di sandbox yang sama: sumber
    /// berkas biasa, tujuan belum ada, folder induk sama (rename,
    /// bukan pindah pohon), tanpa symlink.
    pub fn check_rename(
        &self,
        from: &Path,
        to: &Path,
    ) -> Result<crate::catalog::FileBound, String> {
        let from = validate_relative_path(from.to_str().ok_or("path bukan UTF-8 valid")?)?;
        let to = validate_relative_path(to.to_str().ok_or("path bukan UTF-8 valid")?)?;
        if from == to {
            return Err("nama baru sama dengan nama lama".to_string());
        }
        if from.parent() != to.parent() {
            return Err(
                "ganti nama hanya di folder yang sama di sandbox (bukan memindahkan berkas)"
                    .to_string(),
            );
        }
        let bound = self.file_bound(&from)?;
        self.check_no_symlink_components(&to, true)?;
        if fs::symlink_metadata(self.root.join(&to)).is_ok() {
            return Err("berkas tujuan sudah ada, tidak ditimpa".to_string());
        }
        Ok(bound)
    }

    /// Rename tanpa menimpa. Di Unix: hardlink baru dibuat dengan
    /// `link()` yang gagal atomik bila tujuan sudah ada, lalu nama
    /// lama dicabut; kegagalan mencabut nama lama menggulung nama
    /// baru. Di non-Unix (Windows) `fs::rename` sendiri gagal
    /// bila tujuan sudah ada (MoveFileEx tanpa
    /// MOVEFILE_REPLACE_EXISTING), jadi tidak ada cek-then-rename
    /// kedua: rename langsung dan galat tujuan-ada dipetakan.
    /// Residu non-Unix yang dinyatakan jujur: jendela TOCTOU nama
    /// tetap ada di antara `check_rename` dan rename — tujuan
    /// yang muncul di tengah jalan membuat rename gagal (tidak
    /// pernah menimpa), tetapi sumber yang ditukar berkas lain
    /// seukuran di jendela itu tidak terdeteksi, karena identitas
    /// sesudah di non-Unix hanya membandingkan panjang
    /// (`dev_ino` tidak tersedia). Identitas sesudah dikembalikan
    /// untuk verifikasi.
    pub fn rename_file(
        &self,
        from: &Path,
        to: &Path,
        bound: Option<&crate::catalog::FileBound>,
    ) -> Result<crate::catalog::FileBound, String> {
        let current = self.check_rename(from, to)?;
        if let Some(expected) = bound {
            if current != *expected {
                return Err("berkas sumber berubah sebelum eksekusi; rename dibatalkan".to_string());
            }
        }
        let from_abs = self.root.join(from);
        let to_abs = self.root.join(to);
        #[cfg(unix)]
        {
            // Identitas mentah tanpa cek hardlink: sesudah link()
            // berkas memang punya dua nama sesaat.
            fn identity(path: &Path) -> Option<(u64, u64, u64)> {
                use std::os::unix::fs::MetadataExt;
                let meta = fs::symlink_metadata(path).ok()?;
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return None;
                }
                Some((meta.dev(), meta.ino(), meta.len()))
            }
            let expected = current.dev_ino.map(|(dev, ino)| (dev, ino, current.len));
            fs::hard_link(&from_abs, &to_abs).map_err(|e| {
                format!("ganti nama gagal (tujuan mungkin sudah ada, tidak ditimpa): {e}")
            })?;
            // Balapan tukar nama: berkas yang ter-link atau nama
            // lama yang akan dicabut bukan lagi berkas yang
            // diperiksa. Gulung nama baru saja; berkas lain tidak
            // pernah dicabut/ditinggal di tujuan.
            let linked = identity(&to_abs);
            if linked != expected || identity(&from_abs) != expected {
                if identity(&to_abs) == linked {
                    let _ = fs::remove_file(&to_abs);
                }
                return Err(
                    "berkas sumber berubah di tengah ganti nama; rename dibatalkan dan digulung"
                        .to_string(),
                );
            }
            if let Err(e) = fs::remove_file(&from_abs) {
                if identity(&to_abs) == linked {
                    let _ = fs::remove_file(&to_abs);
                }
                return Err(format!("ganti nama gagal mencabut nama lama: {e}"));
            }
            if identity(&to_abs) != expected {
                if identity(&to_abs) == linked {
                    let _ = fs::remove_file(&to_abs);
                }
                return Err(
                    "ganti nama terjadi tetapi identitas berkas sesudahnya tidak cocok; digulung"
                        .to_string(),
                );
            }
            // Identitas mentah sudah cocok; file_bound di sini
            // bisa menolak hardlink sesaat yang dibuat penukar
            // nama lain dan meninggalkan tujuan terisi sesudah
            // error, jadi bound yang terverifikasi dipakai apa
            // adanya.
            // Return eksplisit: blok cfg(unix) ini bukan ekor
            // fungsi di target non-Unix.
            #[allow(clippy::needless_return)]
            return Ok(current);
        }
        #[cfg(not(unix))]
        {
            // Windows: fs::rename (MoveFileEx tanpa
            // REPLACE_EXISTING) gagal sendiri bila tujuan sudah
            // ada, termasuk tujuan yang muncul sesudah
            // check_rename di atas; cek ulang lewat path hanya
            // menambah jendela balapan tanpa menutupnya.
            fs::rename(&from_abs, &to_abs).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "berkas tujuan sudah ada, tidak ditimpa".to_string()
                } else {
                    format!("ganti nama gagal (tujuan mungkin sudah ada, tidak ditimpa): {e}")
                }
            })?;
            // Identitas sesudah tidak cocok (sumber ditukar di
            // jendela balapan): gulung rename kembali bila nama
            // lama masih kosong, jangan tinggalkan berkas lain
            // di tujuan.
            match self.file_bound(to) {
                Ok(after) if after.len == current.len => Ok(after),
                _ => {
                    if fs::symlink_metadata(&from_abs).is_err() {
                        let _ = fs::rename(&to_abs, &from_abs);
                    }
                    Err(
                        "berkas sumber berubah di tengah ganti nama; rename dibatalkan dan digulung"
                            .to_string(),
                    )
                }
            }
        }
    }

    /// Batas total berkas catatan append.
    pub const MAX_NOTE_BYTES: u64 = 256 * 1024;

    /// Periksa berkas catatan bisa ditambah: belum ada (akan
    /// dibuat) atau berkas biasa tanpa symlink/hardlink dan di
    /// bawah batas total.
    pub fn check_append(&self, rel: &Path, extra: usize) -> Result<(), String> {
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        self.check_no_symlink_components(&rel, true)?;
        let path = self.root.join(&rel);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err("berkas catatan wajib berkas biasa, bukan symlink".to_string());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() > 1 {
                        return Err("berkas catatan hardlink ditolak".to_string());
                    }
                }
                if meta.len() + extra as u64 > Self::MAX_NOTE_BYTES {
                    return Err(format!(
                        "berkas catatan penuh (batas {} byte)",
                        Self::MAX_NOTE_BYTES
                    ));
                }
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("berkas catatan tidak bisa diperiksa: {e}")),
        }
    }

    /// Tambah satu baris teks ke berkas sandbox (buat bila belum
    /// ada, 0600 di Unix). Tidak pernah mengikuti symlink.
    pub fn append_line(&self, rel: &Path, line: &str) -> Result<usize, String> {
        if line.contains(['\n', '\r']) {
            return Err("catatan wajib satu baris".to_string());
        }
        self.check_append(rel, line.len() + 1)?;
        let path = self.root.join(rel);
        let mut options = fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
            use std::os::unix::fs::OpenOptionsExt;
            // NONBLOCK: FIFO yang ditukar di path catatan tidak
            // menggantung open append.
            options.mode(0o600).custom_flags(NOFOLLOW | NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let mut file = options
            .open(&path)
            .map_err(|e| format!("berkas catatan tidak bisa dibuka: {e}"))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("berkas catatan tidak bisa diperiksa: {e}"))?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(
                    "berkas catatan wajib berkas biasa, bukan junction/reparse point".to_string(),
                );
            }
        }
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas catatan wajib berkas biasa".to_string());
        }
        // Batas total diperiksa pada handle di SEMUA platform,
        // bukan hanya Unix: berkas yang tumbuh sesudah
        // check_append tetap tertangkap sebelum menulis.
        if meta.len() + line.len() as u64 + 1 > Self::MAX_NOTE_BYTES {
            return Err("berkas catatan penuh".to_string());
        }
        // Periksa ulang pada handle yang sama sebelum menulis:
        // berkas yang ditukar jadi hardlink sesudah check_append
        // tidak ikut tertulis.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err("berkas catatan hardlink ditolak".to_string());
            }
        }
        #[cfg(not(unix))]
        {
            reject_hardlink(&file)?;
            verify_handle_inside_root(&file, &self.root)?;
        }
        file.write_all(line.as_bytes())
            .and_then(|_| file.write_all(b"\n"))
            .and_then(|_| file.flush())
            .map_err(|e| format!("catatan tidak bisa ditulis: {e}"))?;
        Ok(line.len() + 1)
    }

    /// Baris non-kosong terakhir berkas teks sandbox, bila ada.
    /// Baca terbatas dari ujung berkas catatan.
    pub fn last_line(&self, rel: &Path) -> Result<Option<String>, String> {
        self.verify_root_identity()?;
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        match fs::symlink_metadata(self.root.join(&rel)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            _ => {}
        }
        // read_file membatasi 64 KiB; catatan bisa 256 KiB, jadi
        // baca ekornya saja lewat handle yang sama diperiksa.
        self.check_no_symlink_components(&rel, false)?;
        let path = self.root.join(&rel);
        let mut options = fs::OpenOptions::new();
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
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let mut file = options
            .open(&path)
            .map_err(|e| format!("berkas catatan tidak bisa dibuka: {e}"))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("berkas catatan tidak bisa diperiksa: {e}"))?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(
                    "berkas catatan wajib berkas biasa, bukan junction/reparse point".to_string(),
                );
            }
        }
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas catatan wajib berkas biasa".to_string());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err("berkas catatan hardlink ditolak".to_string());
            }
        }
        #[cfg(not(unix))]
        {
            reject_hardlink(&file)?;
            verify_handle_inside_root(&file, &self.root)?;
        }
        use std::io::{Seek, SeekFrom};
        let tail = meta.len().min(64 * 1024);
        file.seek(SeekFrom::Start(meta.len() - tail))
            .map_err(|e| format!("berkas catatan tidak bisa dibaca: {e}"))?;
        let mut buf = Vec::new();
        Read::by_ref(&mut file)
            .take(tail)
            .read_to_end(&mut buf)
            .map_err(|e| format!("berkas catatan tidak bisa dibaca: {e}"))?;
        let text = String::from_utf8_lossy(&buf);
        Ok(text
            .lines()
            .rev()
            .map(|line| line.trim_end_matches('\r'))
            .find(|line| !line.trim().is_empty())
            .map(|line| line.to_string()))
    }

    /// Cabut baris terakhir persis ini (undo catatan append).
    /// Hanya jalan bila baris terakhir masih persis sama; keadaan
    /// yang sudah berubah ditolak, bukan ditimpa.
    pub fn remove_last_line(&self, rel: &Path, expected: &str) -> Result<(), String> {
        let rel = validate_relative_path(rel.to_str().ok_or("path bukan UTF-8 valid")?)?;
        self.check_no_symlink_components(&rel, false)?;
        let path = self.root.join(&rel);
        let meta = fs::symlink_metadata(&path)
            .map_err(|_| "berkas catatan tidak ditemukan".to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas catatan wajib berkas biasa, bukan symlink".to_string());
        }
        if meta.len() > Self::MAX_NOTE_BYTES {
            return Err("berkas catatan melewati batas; undo ditolak".to_string());
        }
        let content = {
            let mut options = fs::OpenOptions::new();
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
                const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
                options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
            }
            let mut file = options
                .open(&path)
                .map_err(|e| format!("berkas catatan tidak bisa dibuka: {e}"))?;
            let handle_meta = file
                .metadata()
                .map_err(|e| format!("berkas catatan tidak bisa diperiksa: {e}"))?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
                if handle_meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return Err(
                        "berkas catatan wajib berkas biasa, bukan junction/reparse point"
                            .to_string(),
                    );
                }
            }
            if handle_meta.file_type().is_symlink()
                || !handle_meta.is_file()
                || handle_meta.len() > Self::MAX_NOTE_BYTES
            {
                return Err("berkas catatan wajib berkas biasa di bawah batas".to_string());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if handle_meta.nlink() > 1 {
                    return Err("berkas catatan hardlink ditolak".to_string());
                }
            }
            #[cfg(not(unix))]
            {
                reject_hardlink(&file)?;
                verify_handle_inside_root(&file, &self.root)?;
            }
            // Baca terbatas MAX+1: berkas yang tumbuh di
            // tengah baca tidak memaksa alokasi tak terbatas
            // dan tetap tertangkap batasnya.
            let mut bytes = Vec::new();
            Read::by_ref(&mut file)
                .take(Self::MAX_NOTE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("berkas catatan tidak bisa dibaca: {e}"))?;
            if bytes.len() as u64 > Self::MAX_NOTE_BYTES {
                return Err("berkas catatan melewati batas; undo ditolak".to_string());
            }
            String::from_utf8(bytes).map_err(|_| "berkas catatan bukan teks UTF-8".to_string())?
        };
        let trimmed = content.strip_suffix('\n').unwrap_or(&content);
        let (head, last) = match trimmed.rsplit_once('\n') {
            Some((head, last)) => (head, last),
            None => ("", trimmed),
        };
        if last != expected {
            return Err(
                "baris catatan terakhir sudah berubah; undo catatan dibatalkan".to_string(),
            );
        }
        // Tulis ulang lewat berkas sementara baru lalu rename:
        // tidak menulis melalui symlink yang ditukar di tengah.
        // Nama sementara unik per proses+urutan: nama tetap bisa
        // ditanam/ditukar pihak lain dan bertabrakan antar-undo.
        static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let tmp = self
            .root
            .join(format!(".semar-catatan.tmp-{}-{seq}", std::process::id()));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let body = if head.is_empty() {
            String::new()
        } else {
            format!("{head}\n")
        };
        let write_result = options.open(&tmp).and_then(|mut file| {
            file.write_all(body.as_bytes())?;
            file.sync_all()
        });
        if let Err(e) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(format!("undo catatan tidak bisa ditulis: {e}"));
        }
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("undo catatan tidak bisa disimpan: {e}")
        })?;
        #[cfg(unix)]
        if let Ok(dir) = fs::File::open(&self.root) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    #[cfg(unix)]
    fn create_file_unix(&self, rel: &Path, content: &str) -> Result<usize, String> {
        let rel = self.check_create(rel)?;
        let mut file = self.open_components(&rel, true)?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
        file.flush()
            .map_err(|e| format!("tidak bisa menulis berkas: {e}"))?;
        Ok(content.len())
    }
}
