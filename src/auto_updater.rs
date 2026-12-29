//! Mesin Pembaruan Aman `/perbarui/lepas` SEMAR v0.9.8 (Pure Rust, nol dependensi crate).
//! - Parser & pembanding SemVer ketat (`0.9.8-dev < 0.9.8 < 0.9.9`)
//! - Allowlist URL HTTPS khusus repositori resmi `github.com/jacksonsaifudin/semar`
//! - Verifikasi integritas berkas terhadap `SHA256SUMS` (menggunakan `termux_bridge::sha256_hex`)
//! - Penggantian biner aman untuk Windows (`semar.exe` -> `semar.exe.old` -> swap atomik)

use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::termux_bridge::{ct_eq, sha256_hex};

pub const PREFIX_RILIS_RESMI: &str = "https://github.com/jacksonsaifudin/semar/releases/download/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersiSemver {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub prerelease: Option<String>,
}

impl VersiSemver {
    pub fn parse_versi(raw: &str) -> Result<Self, String> {
        let bersih = raw.trim().trim_start_matches('v');
        let (inti, pre) = match bersih.split_once('-') {
            Some((a, b)) if !b.is_empty() => (a, Some(b.to_string())),
            _ => (bersih, None),
        };
        let mut parts = inti.split('.');
        let major = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("versi major tidak sah: {raw}"))?;
        let minor = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("versi minor tidak sah: {raw}"))?;
        let patch = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("versi patch tidak sah: {raw}"))?;
        if parts.next().is_some() {
            return Err(format!("format SemVer berlebih: {raw}"));
        }
        Ok(Self {
            major,
            minor,
            patch,
            prerelease: pre,
        })
    }
}

impl Ord for VersiSemver {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater, // 0.9.8 > 0.9.8-dev
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for VersiSemver {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Menjamin URL unduhan pembaruan berasal dari rilis GitHub resmi SEMAR via HTTPS saja.
pub fn url_rilis_sah(url: &str) -> bool {
    url.starts_with(PREFIX_RILIS_RESMI)
        && !url.contains("..")
        && !url.contains('@')
        && !url.chars().any(|c| c.is_whitespace())
}

/// Mencari hash SHA-256 (64 hex) untuk `nama_berkas` dari isi berkas `SHA256SUMS`.
pub fn cari_hash_di_sha256sums(isi_sums: &str, nama_berkas: &str) -> Option<String> {
    for line in isi_sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = match parts.next() {
            Some(h) => h,
            None => continue,
        };
        let file = match parts.next() {
            Some(f) => f.trim_start_matches('*'),
            None => continue,
        };
        if file == nama_berkas && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Memverifikasi byte arsip/biner unduhan terhadap hash `SHA256SUMS` dengan perbandingan waktu-tetap.
pub fn verifikasi_unduhan_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let actual = sha256_hex(bytes);
    if ct_eq(
        actual.as_bytes(),
        expected_hex.to_ascii_lowercase().as_bytes(),
    ) {
        Ok(())
    } else {
        Err(format!(
            "integritas SHA-256 gagal: diharapkan {expected_hex}, terhitung {actual}"
        ))
    }
}

/// Penggantian biner aman lintas-OS (termasuk Windows yang mengizinkan rename biner aktif).
pub fn ganti_biner_aman(biner_aktif: &Path, biner_baru: &Path) -> Result<(), String> {
    if !biner_baru.is_file() {
        return Err("berkas biner baru tidak ditemukan".to_string());
    }
    let mut os_cadangan = OsString::from(biner_aktif.as_os_str());
    os_cadangan.push(".old");
    let cadangan = PathBuf::from(os_cadangan);
    if cadangan.exists() {
        let _ = fs::remove_file(&cadangan);
    }
    if biner_aktif.exists() {
        fs::rename(biner_aktif, &cadangan)
            .map_err(|e| format!("gagal memindahkan biner aktif ke cadangan: {e}"))?;
    }
    if let Err(e) = fs::rename(biner_baru, biner_aktif) {
        // Rollback bila swap gagal
        let _ = fs::rename(&cadangan, biner_aktif);
        return Err(format!("gagal memasang biner baru (rollback selesai): {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perbandingan_semver_dan_allowlist_url() {
        let v_dev = VersiSemver::parse_versi("v0.9.8-dev").expect("sah");
        let v_rel = VersiSemver::parse_versi("v0.9.8").expect("sah");
        let v_old = VersiSemver::parse_versi("0.9.7").expect("sah");
        assert!(v_old < v_dev);
        assert!(v_dev < v_rel);

        assert!(url_rilis_sah(
            "https://github.com/jacksonsaifudin/semar/releases/download/v0.9.8/semar-v0.9.8-windows-x86_64.zip"
        ));
        assert!(!url_rilis_sah(
            "http://github.com/jacksonsaifudin/semar/releases/download/v0.9.8/a.zip"
        ));
        assert!(!url_rilis_sah("https://evil.example/semar.zip"));
    }

    #[test]
    fn verifikasi_sha256sums_lolos_dan_tolak_tamper() {
        let data = b"semar-binary-bytes";
        let hash = sha256_hex(data);
        let sums = format!("{hash}  semar-v0.9.8-windows-x86_64.zip\n");
        let found =
            cari_hash_di_sha256sums(&sums, "semar-v0.9.8-windows-x86_64.zip").expect("ketemu");
        assert!(verifikasi_unduhan_sha256(data, &found).is_ok());
        assert!(verifikasi_unduhan_sha256(b"tampered", &found).is_err());
    }
}
