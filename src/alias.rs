//! Alias perintah pemilik, disimpan lokal di berkas konfigurasi
//! operator di luar sandbox (`--alias-file`).
//!
//! Alias bukan otoritas tersimpan yang bisa menyelundupkan aksi:
//! ekspansinya di-parse dan diklasifikasi ulang penuh tiap kali
//! jalan, tanpa rantai/rekursi; ekspansi berisiko langsung jalan
//! pemilik atas aksi persisnya (alias bukan ucapan langsung
//! pemilik), ekspansi tak dikenal adalah klarifikasi. Nama alias
//! tidak boleh menimpa kata kerja bawaan. Berkas
//! alias tidak bisa ditulis perintah SEMAR karena tinggal di luar
//! sandbox dan hanya diubah lewat aksi alias langsung jalan.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::command::is_invisible_format;

pub const MAX_ALIASES: usize = 64;
pub const MAX_ALIAS_NAME_BYTES: usize = 32;
pub const MAX_ALIAS_EXPANSION_BYTES: usize = 512;
const MAX_ALIAS_FILE_BYTES: u64 = 64 * 1024;

/// Kata yang tidak boleh menjadi nama alias: kata kerja bawaan
/// dan kata follow-up. Alias bernama sama akan
/// menimpa makna perintah asli.
const RESERVED: &[&str] = &[
    "status",
    "berhenti",
    "stop",
    "reset",
    "pulihkan",
    "notifikasi",
    "notify",
    "daftar",
    "list",
    "jendela",
    "active",
    "aktifkan",
    "activate",
    "tangkap",
    "screenshot",
    "baca",
    "read",
    "buat",
    "create",
    "tulis",
    "write",
    "buka",
    "bukakan",
    "bukain",
    "open",
    "ketik",
    "type",
    "tekan",
    "press",
    "kursor",
    "mouse",
    "gerak",
    "klik",
    "click",
    "gulir",
    "scroll",
    "fokus",
    "focus",
    "tutup",
    "close",
    "volume",
    "pengaturan",
    "settings",
    "pindah",
    "tab",
    "salin",
    "copy",
    "cari",
    "search",
    "ganti",
    "rename",
    "ubah",
    "atur",
    "set",
    "bisukan",
    "mute",
    "unmute",
    "kecerahan",
    "brightness",
    "jangan",
    "matikan",
    "putar",
    "jeda",
    "pause",
    "play",
    "lagu",
    "media",
    "kunci",
    "lock",
    "mode",
    "dark",
    "timer",
    "alarm",
    "ingatkan",
    "pengingat",
    "remind",
    "batalkan",
    "cancel",
    "briefing",
    "sekarang",
    "jam",
    "tanggal",
    "baterai",
    "battery",
    "catat",
    "catatan",
    "note",
    "ambil",
    "take",
    "bandingkan",
    "state",
    "katalog",
    "catalog",
    "cek",
    "check",
    "alias",
    "cabut",
    "remove",
    "ulangi",
    "repeat",
    "undo",
    "yang",
    "berikutnya",
    "sebelumnya",
    "lanjutkan",
    "continue",
    "setujui",
    "ya",
    "tidak",
    "next",
    "previous",
    "switch",
    "what",
    "do",
    "ingat",
    "remember",
    "lupakan",
    "forget",
    "memori",
    "memory",
    "recall",
    "lihat",
    // Kata kerja berisiko juga kata bawaan: bukan nama alias.
    "hapus",
    "delete",
    "rm",
    "del",
    "unlink",
    "format",
    "shell",
    "terminal",
    "powershell",
    "cmd",
    "bash",
    "sh",
    "zsh",
    "exec",
    "run",
    "jalankan",
    "password",
    "sandi",
    "login",
    "uang",
    "transfer",
    "bayar",
    "payment",
    "pay",
    "beli",
    "buy",
    "jual",
    "sell",
    "sudo",
    "chmod",
    "chown",
    "kill",
];

pub fn validate_alias_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() || name.len() > MAX_ALIAS_NAME_BYTES {
        return Err(format!("nama alias wajib 1-{MAX_ALIAS_NAME_BYTES} byte"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
    {
        return Err("nama alias hanya huruf/angka/strip/garis bawah dan diawali huruf".to_string());
    }
    // Satu sumber kebenaran kata bawaan: daftar cadangan lokal
    // ditambah kata awal perintah dikenal (termasuk panggilan
    // "semar"/"smart", follow-up "lanjut", grounding
    // select/pilih/isi, dan kata kerja katalog). Alias tidak
    // pernah menimpa makna bawaan mana pun.
    if RESERVED.contains(&name.as_str())
        || matches!(
            name.as_str(),
            "semar"
                | "semmar"
                | "semahr"
                | "semarrr"
                | "smart"
                | "semart"
                | "lanjut"
                | "tolong"
                | "please"
                | "hei"
                | "hai"
                | "halo"
                | "hey"
                | "woi"
                | "eh"
                | "ayo"
                | "cepat"
                | "sudah"
                | "udah"
                | "tick"
                | "klik"
                | "tekan"
        )
        || crate::command::WAKE_COMMAND_WORDS.contains(&name.as_str())
        || crate::catalog::CATALOG
            .iter()
            .any(|entry| entry.verbs.contains(&name.as_str()))
    {
        return Err(format!(
            "nama alias '{name}' menimpa kata kerja bawaan; pilih nama lain"
        ));
    }
    Ok(name)
}

pub fn validate_alias_expansion(expansion: &str) -> Result<String, String> {
    let expansion = expansion.trim();
    if expansion.is_empty() || expansion.len() > MAX_ALIAS_EXPANSION_BYTES {
        return Err(format!(
            "ekspansi alias wajib 1-{MAX_ALIAS_EXPANSION_BYTES} byte"
        ));
    }
    if expansion
        .chars()
        .any(|c| (c.is_control() && c != '\t') || is_invisible_format(c))
    {
        return Err("ekspansi alias mengandung karakter kontrol/tak terlihat".to_string());
    }
    Ok(expansion.to_string())
}

/// Muat berkas alias operator. Berkas belum ada = peta kosong.
/// Berkas rusak/symlink/terlalu besar gagal tertutup: alias tidak
/// pernah ditebak dari berkas yang tidak utuh.
///
/// Berkas dibuka sekali secara aman lalu dinilai dan dibaca dari
/// handle yang sama, tanpa check-then-open lewat path: tukar
/// symlink/FIFO/hardlink di antara pemeriksaan dan pembacaan
/// tidak bisa mengalihkan isi yang dimuat. Di Unix buka memakai
/// `O_NOFOLLOW|O_NONBLOCK` (FIFO tidak menggantung, lalu ditolak
/// dari metadata handle); di Windows
/// `FILE_FLAG_OPEN_REPARSE_POINT` (symlink/junction dibuka apa
/// adanya lalu ditolak dari atribut handle, hardlink ditolak
/// pada handle yang sama).
pub fn load_aliases(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut options = std::fs::OpenOptions::new();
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
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("berkas alias tidak bisa dibuka: {e}")),
    };
    let meta = file
        .metadata()
        .map_err(|e| format!("berkas alias tidak bisa diperiksa: {e}"))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("berkas alias tidak boleh junction/reparse point".to_string());
        }
    }
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("berkas alias wajib berkas biasa, bukan symlink".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // Tepat satu tautan: hardlink bisa menunjuk berkas di luar
        // folder konfigurasi operator.
        if meta.nlink() != 1 {
            return Err("berkas alias hardlink ditolak".to_string());
        }
        // Berkas otoritas: tidak boleh bisa ditulis pengguna lain.
        if meta.permissions().mode() & 0o022 != 0 {
            return Err(
                "berkas alias bisa ditulis pengguna lain; perketat izinnya (chmod 600)".to_string(),
            );
        }
    }
    #[cfg(not(unix))]
    crate::sandbox::reject_hardlink(&file)
        .map_err(|cause| format!("berkas alias ditolak: {cause}"))?;
    if meta.len() > MAX_ALIAS_FILE_BYTES {
        return Err("berkas alias terlalu besar".to_string());
    }
    // Baca dari handle yang sama, terbatas MAX+1: berkas yang
    // tumbuh sesudah metadata dibaca tetap tertangkap batasnya.
    let mut buf = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_ALIAS_FILE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("berkas alias tidak bisa dibaca: {e}"))?;
    if buf.len() as u64 > MAX_ALIAS_FILE_BYTES {
        return Err("berkas alias terlalu besar".to_string());
    }
    let text = String::from_utf8(buf).map_err(|_| "berkas alias bukan teks UTF-8".to_string())?;
    parse_alias_text(&text)
}

pub fn parse_alias_text(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, expansion) = line.split_once('\t').ok_or_else(|| {
            format!(
                "berkas alias baris {} tidak berbentuk nama<TAB>perintah",
                index + 1
            )
        })?;
        let name = validate_alias_name(name)
            .map_err(|e| format!("berkas alias baris {}: {e}", index + 1))?;
        let expansion = validate_alias_expansion(expansion)
            .map_err(|e| format!("berkas alias baris {}: {e}", index + 1))?;
        if map.insert(name.clone(), expansion).is_some() {
            return Err(format!("alias '{name}' dobel di berkas alias"));
        }
        if map.len() > MAX_ALIASES {
            return Err(format!("alias melebihi batas {MAX_ALIASES}"));
        }
    }
    Ok(map)
}

pub fn render_alias_text(map: &BTreeMap<String, String>) -> String {
    let mut out = String::from(
        "# Alias SEMAR. Ekspansi di-parse+klasifikasi ulang tiap jalan; tanpa rantai.\n",
    );
    for (name, expansion) in map {
        out.push_str(&format!("{name}\t{expansion}\n"));
    }
    out
}

/// Simpan peta alias atomik-ish: berkas sementara baru di folder
/// yang sama (0600 di Unix), lalu rename menimpa berkas alias.
pub fn save_aliases(path: &Path, map: &BTreeMap<String, String>) -> Result<(), String> {
    if map.len() > MAX_ALIASES {
        return Err(format!("alias melebihi batas {MAX_ALIASES}"));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("berkas alias wajib punya folder induk")?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|_| format!("folder berkas alias tidak ditemukan: {}", parent.display()))?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("folder berkas alias wajib folder biasa, bukan symlink".to_string());
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas alias wajib berkas biasa, bukan symlink".to_string());
        }
    }
    static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp: PathBuf = parent.join(format!(".semar-alias.tmp-{}-{seq}", std::process::id()));
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("berkas alias tidak bisa ditulis: {e}")),
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = options.open(&tmp).and_then(|mut file| {
        file.write_all(render_alias_text(map).as_bytes())?;
        file.sync_all()
    });
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("berkas alias tidak bisa ditulis: {e}"));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("berkas alias tidak bisa disimpan: {e}")
    })?;
    // Rename harus awet sesudah crash: sinkron direktori induk.
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_alias_tidak_menimpa_bawaan() {
        assert!(validate_alias_name("kerjaan").is_ok());
        assert!(validate_alias_name("status").is_err());
        assert!(validate_alias_name("hapus").is_err());
        assert!(validate_alias_name("dua kata").is_err());
        assert!(validate_alias_name("9lives").is_err());
    }

    #[test]
    fn teks_alias_terbatas_dan_dobel_ditolak() {
        let map = parse_alias_text("# komentar\nkerjaan\tbuka firefox\n").unwrap();
        assert_eq!(map.get("kerjaan").map(|s| s.as_str()), Some("buka firefox"));
        assert!(parse_alias_text("kerjaan buka firefox\n").is_err());
        assert!(parse_alias_text("a\tstatus\na\tstatus\n").is_err());
        assert!(parse_alias_text("status\tvolume naik\n").is_err());
    }
}
