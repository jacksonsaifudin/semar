//! Pilar 6 (v0.9.4): manifest kapabilitas + remote companion
//! + golden eval.
//!
//! Setiap server MCP dan skill ajaran menyatakan
//! kapabilitasnya di manifest: direktori yang boleh disentuh,
//! domain yang boleh dihubungi, dan jaringan hidup/mati.
//! Bawaan (default) adalah TANPA jaringan dan tanpa direktori:
//! kapabilitas harus dinyatakan eksplisit, bukan diasumsikan.
//! Manifest adalah pagar untuk kode luar (MCP/skill), bukan
//! izin baru untuk perintah langsung Bos — perintah Bos tidak
//! melewati modul ini.
//!
//! Remote companion: kendali SEMAR dari perangkat lain di
//! jaringan lokal Bos (LAN/Tailscale). Bind hanya alamat
//! loopback/LAN/CGNAT Tailscale — alamat publik dan
//! `0.0.0.0` ditolak. Pairing memakai token sekali pakai
//! berumur pendek yang hanya disimpan sebagai hash SHA-256;
//! sesudah pairing, sesi berumur terbatas juga hanya hash.
//! Batas laju per IP, kunci sesudah gagal autentikasi
//! berulang, dan saklar mati (kill-switch) yang memutus
//! companion seketika — termasuk dari Berhenti Darurat HUD.
//!
//! Companion berbicara HTTP teks terang (tanpa TLS): di LAN
//! biasa token pairing/sesi dan perintah bisa dibaca
//! penyadap di jaringan yang sama. Jalur yang aman hanya
//! loopback, Tailscale, atau terowongan SSH — lihat
//! `PERINGATAN_COMPANION_HTTP`, yang wajib ditampilkan
//! respons `/companion/mulai` ke Bos. Permintaan ber-`Origin`
//! apa pun atau `Sec-Fetch-Site: cross-site` ditolak
//! (anti-CSRF dari peramban), POST wajib
//! `Content-Type: application/json`, dan framing ambigu
//! (`Transfer-Encoding`, `Content-Length` ganda, body
//! terpotong) ditolak 400.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Umur token pairing (10 menit, sekali pakai).
pub const UMUR_PAIRING_MS: u64 = 10 * 60 * 1_000;
/// Umur token sesi companion (12 jam).
pub const UMUR_SESI_MS: u64 = 12 * 60 * 60 * 1_000;
/// Batas permintaan companion per IP per menit.
pub const MAKS_PERMINTAAN_PER_MENIT: usize = 30;
/// Gagal autentikasi berurutan sebelum IP dikunci.
pub const MAKS_GAGAL_AUTH: usize = 5;
/// Lama kunci IP sesudah gagal autentikasi berulang.
pub const KUNCI_AUTH_MS: u64 = 5 * 60 * 1_000;
/// Peringatan wajib respons `/companion/mulai`: companion
/// adalah HTTP teks terang tanpa TLS, jadi di LAN biasa
/// token dan perintah terbaca penyadap se-jaringan. Aman
/// hanya lewat loopback, Tailscale, atau terowongan SSH.
pub const PERINGATAN_COMPANION_HTTP: &str = "Companion memakai HTTP teks terang (tanpa TLS): \
    di LAN biasa token pairing/sesi dan perintah bisa dibaca penyadap di jaringan yang sama. \
    Pakai hanya lewat loopback, Tailscale, atau terowongan SSH; jangan di Wi-Fi publik/bersama.";
const MAKS_HEADER_COMPANION: usize = 16 * 1024;
const MAKS_BODY_COMPANION: usize = 16 * 1024;
const MAKS_KONEKSI_COMPANION: usize = 16;

fn sekarang_ms() -> u64 {
    crate::daemon::sekarang_ms()
}

/// Jenis pemilik kapabilitas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JenisKapabilitas {
    Mcp,
    Skill,
}

impl JenisKapabilitas {
    pub fn label(self) -> &'static str {
        match self {
            JenisKapabilitas::Mcp => "mcp",
            JenisKapabilitas::Skill => "skill",
        }
    }

    pub fn parse(teks: &str) -> Option<Self> {
        match teks.trim().to_ascii_lowercase().as_str() {
            "mcp" => Some(JenisKapabilitas::Mcp),
            "skill" => Some(JenisKapabilitas::Skill),
            _ => None,
        }
    }
}

/// Manifest kapabilitas satu konektor MCP / skill.
/// Bawaan: tanpa jaringan, tanpa direktori, tanpa domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestKapabilitas {
    pub nama: String,
    pub jenis: JenisKapabilitas,
    /// Akar direktori absolut yang boleh disentuh.
    pub direktori: Vec<PathBuf>,
    /// Domain yang boleh dihubungi; `*.contoh.com` = satu
    /// label subdomain. Hanya berarti bila `jaringan` hidup.
    pub domain: Vec<String>,
    /// Jaringan keluar hidup? Bawaan mati.
    pub jaringan: bool,
}

impl ManifestKapabilitas {
    /// Manifest paling ketat: tidak ada apa-apa yang boleh.
    pub fn tanpa_apa_apa(nama: &str, jenis: JenisKapabilitas) -> Self {
        ManifestKapabilitas {
            nama: nama.to_string(),
            jenis,
            direktori: Vec::new(),
            domain: Vec::new(),
            jaringan: false,
        }
    }

    pub fn ringkasan(&self) -> String {
        format!(
            "{} ({}) | jaringan {} | direktori {} | domain {}",
            self.nama,
            self.jenis.label(),
            if self.jaringan { "hidup" } else { "mati" },
            if self.direktori.is_empty() {
                "-".to_string()
            } else {
                self.direktori
                    .iter()
                    .map(|d| d.display().to_string())
                    .collect::<Vec<_>>()
                    .join(";")
            },
            if self.domain.is_empty() {
                "-".to_string()
            } else {
                self.domain.join(";")
            },
        )
    }
}

/// Nama manifest sah: 1-64 karakter alfanumerik/-/_/spasi.
pub fn nama_manifest_sah(nama: &str) -> bool {
    let nama = nama.trim();
    !nama.is_empty()
        && nama.len() <= 64
        && nama
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.'))
}

/// Lepas kurung siku host IPv6 (`[::1]` -> `::1`); bentuk
/// lain dikembalikan apa adanya.
fn lepas_kurung_host(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|sisa| sisa.strip_suffix(']'))
        .unwrap_or(host)
}

/// IP yang tidak pernah boleh dihubungi kode luar: link-local
/// IPv4 169.254/16 (metadata cloud + ECS), link-local IPv6
/// fe80::/10, metadata IPv6 fd00:ec2::254, "this host"
/// 0.0.0.0/8, dan tak tentu `::`. IPv4-mapped IPv6
/// (`::ffff:a.b.c.d`) dinilai sebagai IPv4-nya.
fn ip_metadata(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 0 || (o[0] == 169 && o[1] == 254)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_metadata(IpAddr::V4(v4));
            }
            let seg = v6.segments();
            // IPv4-compatible lama ::a.b.c.d yang menanam
            // alamat metadata/link-local tetap ditolak
            // (::1 loopback tidak ikut: oktet pertamanya 0
            // tetapi itu bukan 169.254/16).
            if seg[..6] == [0; 6] {
                let tertanam = [
                    (seg[6] >> 8) as u8,
                    seg[6] as u8,
                    (seg[7] >> 8) as u8,
                    seg[7] as u8,
                ];
                if tertanam[0] == 169 && tertanam[1] == 254 {
                    return true;
                }
            }
            v6.is_unspecified()
                || (seg[0] & 0xffc0) == 0xfe80
                || v6 == std::net::Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x254)
        }
    }
}

/// Bentuk IPv4 longgar ala peramban (satu angka, oktal,
/// heksadesimal, bagian terakhir melebar) yang bukan IPv4
/// kanonik: `2852039166`, `169.254.43518`, `0xa9fea9fe`.
/// Bentuk begini tidak pernah sah di manifest, dan bila
/// menunjuk rentang metadata tetap dihitung metadata.
fn ip_longgar_metadata(host: &str) -> bool {
    let bagian: Vec<&str> = host.split('.').collect();
    if bagian.is_empty() || bagian.len() > 4 {
        return false;
    }
    let mut nilai: Vec<u64> = Vec::new();
    for satu in &bagian {
        if satu.is_empty() {
            return false;
        }
        let parsed = if let Some(hex) = satu.strip_prefix("0x") {
            u64::from_str_radix(hex, 16)
        } else if satu.len() > 1 && satu.starts_with('0') {
            u64::from_str_radix(satu, 8)
        } else if satu.chars().all(|c| c.is_ascii_digit()) {
            satu.parse::<u64>()
        } else {
            return false;
        };
        match parsed {
            Ok(n) => nilai.push(n),
            Err(_) => return false,
        }
    }
    // Bagian terakhir menampung sisa byte; bagian lain
    // wajib satu byte.
    let sisa_byte = 4 - (nilai.len() - 1);
    if nilai[..nilai.len() - 1].iter().any(|n| *n > 255)
        || *nilai.last().unwrap() >= 1u64 << (8 * sisa_byte)
    {
        return false;
    }
    let mut oktet = [0u8; 4];
    for (i, n) in nilai[..nilai.len() - 1].iter().enumerate() {
        oktet[i] = *n as u8;
    }
    let terakhir = *nilai.last().unwrap();
    for i in 0..sisa_byte {
        oktet[4 - sisa_byte + i] = (terakhir >> (8 * (sisa_byte - 1 - i))) as u8;
    }
    ip_metadata(IpAddr::V4(std::net::Ipv4Addr::from(oktet)))
}

/// Host metadata cloud yang tidak pernah boleh dihubungi
/// kode luar, walau tertulis di manifest. Host diurai
/// sebagai `IpAddr` sesudah kurung siku dilepas, jadi
/// bentuk mengembang/terpetakan (`[fd00:ec2:0:0:0:0:0:254]`,
/// `::ffff:169.254.169.254`) tertangkap sama seperti
/// bentuk kanoniknya.
pub fn host_metadata(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if matches!(
        host.as_str(),
        "metadata.google.internal" | "metadata.goog" | "instance-data"
    ) {
        return true;
    }
    let inti = lepas_kurung_host(&host);
    // Zone id link-local (fe80::1%eth0, di URL %25eth0)
    // tidak mengubah alamatnya.
    let inti = inti.split('%').next().unwrap_or(inti);
    if let Ok(ip) = inti.parse::<IpAddr>() {
        return ip_metadata(ip);
    }
    ip_longgar_metadata(inti)
}

/// Domain manifest sah: label DNS biasa, boleh awalan `*.`,
/// tanpa skema/port/path/kredensial. IP literal sah kecuali
/// metadata (ditolak di sini juga).
pub fn domain_manifest_sah(domain: &str) -> bool {
    let domain = domain.trim().trim_end_matches('.');
    if domain.is_empty() || domain.len() > 253 {
        return false;
    }
    let inti = domain.strip_prefix("*.").unwrap_or(domain);
    if inti.is_empty() || inti.contains('*') {
        return false;
    }
    if host_metadata(inti) {
        return false;
    }
    if lepas_kurung_host(inti).parse::<IpAddr>().is_ok() {
        return true;
    }
    // Bentuk mirip IP tetapi bukan IP kanonik (angka tunggal,
    // oktal/heksa, bagian melebar) bukan domain DNS sah:
    // peramban bisa menguraikannya jadi alamat lain.
    if inti.split('.').all(|label| {
        // Label di-lowercase dulu: "0X7F000001" sama samar
        // dengan "0x7f000001" bagi pengurai alamat peramban.
        let rendah = label.to_ascii_lowercase();
        !label.is_empty()
            && (label.chars().all(|c| c.is_ascii_digit())
                || rendah.strip_prefix("0x").is_some_and(|hex| {
                    !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit())
                }))
    }) {
        return false;
    }
    inti.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) && inti.contains('.')
}

/// Parse manifest dari teks lokal Bos. Satu baris per
/// manifest, `#` komentar:
/// `nama | mcp|skill | dir1;dir2 | domain1;domain2 | jaringan:ya|tidak`
/// Kolom domain/jaringan boleh kosong; jaringan bawaan mati.
/// Domain terisi tetapi jaringan mati = galat eksplisit
/// (tidak diam-diam diabaikan). Baris rusak ditolak dengan
/// nomor baris.
pub fn parse_manifest(teks: &str) -> Result<Vec<ManifestKapabilitas>, String> {
    let mut out: Vec<ManifestKapabilitas> = Vec::new();
    for (nomor, baris) in teks.lines().enumerate() {
        let baris = baris.trim();
        if baris.is_empty() || baris.starts_with('#') {
            continue;
        }
        let kolom: Vec<&str> = baris.split('|').map(|k| k.trim()).collect();
        if kolom.len() < 3 || kolom.len() > 5 {
            return Err(format!(
                "manifest baris {}: wajib nama|jenis|direktori[|domain[|jaringan:ya/tidak]]",
                nomor + 1
            ));
        }
        let nama = kolom[0];
        if !nama_manifest_sah(nama) {
            return Err(format!("manifest baris {}: nama tidak valid", nomor + 1));
        }
        if out.iter().any(|m: &ManifestKapabilitas| m.nama == nama) {
            return Err(format!("manifest baris {}: nama {nama} dobel", nomor + 1));
        }
        let jenis = JenisKapabilitas::parse(kolom[1])
            .ok_or_else(|| format!("manifest baris {}: jenis wajib mcp atau skill", nomor + 1))?;
        let mut direktori = Vec::new();
        if !kolom[2].is_empty() {
            for dir in kolom[2]
                .split(';')
                .map(|d| d.trim())
                .filter(|d| !d.is_empty())
            {
                let path = PathBuf::from(dir);
                if !path.is_absolute() {
                    return Err(format!(
                        "manifest baris {}: direktori wajib absolut: {dir}",
                        nomor + 1
                    ));
                }
                if path.components().any(|c| matches!(c, Component::ParentDir)) {
                    return Err(format!(
                        "manifest baris {}: direktori tidak boleh memuat ..: {dir}",
                        nomor + 1
                    ));
                }
                direktori.push(path);
            }
        }
        let mut domain = Vec::new();
        if kolom.len() >= 4 && !kolom[3].is_empty() {
            for d in kolom[3]
                .split(';')
                .map(|d| d.trim())
                .filter(|d| !d.is_empty())
            {
                if !domain_manifest_sah(d) {
                    return Err(format!(
                        "manifest baris {}: domain tidak valid: {d}",
                        nomor + 1
                    ));
                }
                domain.push(d.trim_end_matches('.').to_ascii_lowercase());
            }
        }
        let jaringan = if kolom.len() >= 5 && !kolom[4].is_empty() {
            let nilai = kolom[4]
                .strip_prefix("jaringan:")
                .unwrap_or(kolom[4])
                .trim()
                .to_ascii_lowercase();
            match nilai.as_str() {
                "ya" | "hidup" | "true" | "1" => true,
                "tidak" | "mati" | "false" | "0" => false,
                _ => {
                    return Err(format!(
                        "manifest baris {}: jaringan wajib ya/tidak",
                        nomor + 1
                    ))
                }
            }
        } else {
            false
        };
        if !domain.is_empty() && !jaringan {
            return Err(format!(
                "manifest baris {}: domain terisi tetapi jaringan mati; nyalakan jaringan:ya secara eksplisit atau kosongkan domain",
                nomor + 1
            ));
        }
        out.push(ManifestKapabilitas {
            nama: nama.to_string(),
            jenis,
            direktori,
            domain,
            jaringan,
        });
    }
    Ok(out)
}

/// Keputusan pemeriksaan kapabilitas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeputusanKapabilitas {
    Izinkan,
    Tolak { alasan: String },
}

impl KeputusanKapabilitas {
    pub fn boleh(&self) -> bool {
        *self == KeputusanKapabilitas::Izinkan
    }

    fn tolak(alasan: impl Into<String>) -> Self {
        KeputusanKapabilitas::Tolak {
            alasan: alasan.into(),
        }
    }
}

/// Kanonikalisasi aman: bagian yang ada dikanonikkan (symlink
/// terurai), sisa komponen ditempel apa adanya; `..` di sisa
/// ditolak. Dengan begitu symlink yang kabur dari akar
/// manifest tertangkap, dan berkas yang belum ada tetap bisa
/// dinilai dari leluhur terdekatnya.
fn kanonik_aman(path: &Path) -> Option<PathBuf> {
    let mut sisa: Vec<std::ffi::OsString> = Vec::new();
    let mut kini = path.to_path_buf();
    loop {
        if let Ok(kanonik) = kini.canonicalize() {
            let mut hasil = kanonik;
            for komponen in sisa.iter().rev() {
                if komponen == ".." {
                    return None;
                }
                hasil.push(komponen);
            }
            return Some(hasil);
        }
        let nama = kini.file_name()?.to_os_string();
        sisa.push(nama);
        kini = kini.parent()?.to_path_buf();
    }
}

/// Bolehkan manifest menyentuh `path`? Path wajib absolut dan
/// berada di dalam salah satu akar direktori manifest sesudah
/// kanonikalisasi (symlink kabur ditolak).
pub fn cek_path(manifest: &ManifestKapabilitas, path: &Path) -> KeputusanKapabilitas {
    if !path.is_absolute() {
        return KeputusanKapabilitas::tolak(format!("path wajib absolut: {}", path.display()));
    }
    if manifest.direktori.is_empty() {
        return KeputusanKapabilitas::tolak(format!(
            "manifest {} tidak mengizinkan direktori apa pun",
            manifest.nama
        ));
    }
    let Some(target) = kanonik_aman(path) else {
        return KeputusanKapabilitas::tolak(format!(
            "path tidak bisa dikanonikkan aman: {}",
            path.display()
        ));
    };
    for akar in &manifest.direktori {
        if let Some(akar_kanonik) = kanonik_aman(akar) {
            if target == akar_kanonik || target.starts_with(&akar_kanonik) {
                return KeputusanKapabilitas::Izinkan;
            }
        }
    }
    KeputusanKapabilitas::tolak(format!(
        "path {} di luar direktori manifest {}",
        path.display(),
        manifest.nama
    ))
}

/// Bolehkan manifest menghubungi `host`? Jaringan mati =
/// semua ditolak. Host metadata selalu ditolak. Kecocokan
/// persis, atau `*.domain` untuk tepat satu label subdomain.
pub fn cek_domain(manifest: &ManifestKapabilitas, host: &str) -> KeputusanKapabilitas {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return KeputusanKapabilitas::tolak("host kosong");
    }
    if host_metadata(&host) {
        return KeputusanKapabilitas::tolak(format!(
            "host metadata {host} tidak pernah boleh dihubungi kode luar"
        ));
    }
    if !manifest.jaringan {
        return KeputusanKapabilitas::tolak(format!(
            "manifest {} jaringan mati (bawaan tanpa jaringan)",
            manifest.nama
        ));
    }
    // IP literal dibandingkan kanonik: kurung siku dilepas
    // dan IPv4-mapped dilipat ke IPv4, di host maupun pola.
    let kanonik = |teks: &str| -> String {
        let inti = lepas_kurung_host(teks.trim().trim_end_matches('.'));
        match inti.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
                Some(v4) => v4.to_string(),
                None => v6.to_string(),
            },
            Ok(ip) => ip.to_string(),
            Err(_) => inti.to_ascii_lowercase(),
        }
    };
    let host = kanonik(&host);
    for pola in &manifest.domain {
        if let Some(sufiks) = pola.strip_prefix("*.") {
            if let Some(label) = host.strip_suffix(&format!(".{}", kanonik(sufiks))) {
                if !label.is_empty() && !label.contains('.') {
                    return KeputusanKapabilitas::Izinkan;
                }
            }
        } else if host == kanonik(pola) {
            return KeputusanKapabilitas::Izinkan;
        }
    }
    KeputusanKapabilitas::tolak(format!(
        "domain {host} tidak ada di manifest {}",
        manifest.nama
    ))
}

/// Bolehkan manifest membuka `url`? Hanya http/https, tanpa
/// kredensial di URL, host dinilai `cek_domain`.
pub fn cek_url(manifest: &ManifestKapabilitas, url: &str) -> KeputusanKapabilitas {
    let url = url.trim();
    if url.len() > 2_048 || url.chars().any(|c| c.is_control() || c == ' ' || c == '\\') {
        return KeputusanKapabilitas::tolak("URL tidak valid");
    }
    let Some((skema, sisa)) = url.split_once("://") else {
        return KeputusanKapabilitas::tolak("URL wajib berskema http/https");
    };
    if !matches!(skema.to_ascii_lowercase().as_str(), "http" | "https") {
        return KeputusanKapabilitas::tolak(format!("skema {skema} tidak diizinkan"));
    }
    let otoritas = sisa.split(['/', '?', '#']).next().unwrap_or("");
    if otoritas.contains('@') {
        return KeputusanKapabilitas::tolak("URL berkredensial tidak diizinkan");
    }
    let host = if let Some(akhir) = otoritas.strip_prefix('[') {
        match akhir.split_once(']') {
            Some((host, _)) => host.to_string(),
            None => return KeputusanKapabilitas::tolak("host IPv6 tidak valid"),
        }
    } else {
        otoritas
            .rsplit_once(':')
            .map(|(host, port)| {
                if port.parse::<u16>().is_ok() {
                    host.to_string()
                } else {
                    otoritas.to_string()
                }
            })
            .unwrap_or_else(|| otoritas.to_string())
    };
    if host.is_empty() {
        return KeputusanKapabilitas::tolak("URL tanpa host");
    }
    cek_domain(manifest, &host)
}

// =====================================================================
// Remote companion LAN/Tailscale
// =====================================================================

/// Alamat yang boleh di-bind companion: loopback, LAN privat
/// (RFC1918 + ULA IPv6), link-local, dan CGNAT 100.64/10
/// (Tailscale). Alamat publik dan tak tentu (0.0.0.0/::)
/// ditolak — companion tidak pernah terbuka ke internet.
pub fn alamat_bind_boleh(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn validasi_bind(alamat: SocketAddr) -> Result<SocketAddr, String> {
    if alamat.ip().is_unspecified() {
        return Err(
            "bind companion ke 0.0.0.0/:: ditolak; sebut alamat LAN/Tailscale persis".to_string(),
        );
    }
    if !alamat_bind_boleh(alamat.ip()) {
        return Err(format!(
            "bind companion hanya loopback/LAN/Tailscale, bukan {}",
            alamat.ip()
        ));
    }
    Ok(alamat)
}

fn hash_token(token: &str) -> String {
    crate::sha256::sha256_hex(token.as_bytes())
}

fn token_cocok(token: &str, hash_tersimpan: &str) -> bool {
    crate::sha256::constant_time_eq(hash_token(token).as_bytes(), hash_tersimpan.as_bytes())
}

/// Token pairing sekali pakai; yang disimpan hanya hash-nya.
#[derive(Debug, Clone)]
pub struct TokenPairing {
    hash: String,
    pub kedaluwarsa_ms: u64,
    terpakai: bool,
}

impl TokenPairing {
    /// Buat pairing baru: teks polos dikembalikan SEKALI untuk
    /// ditampilkan ke Bos; struktur ini hanya memegang hash.
    pub fn buat(sekarang: u64) -> (String, Self) {
        let teks = crate::sha256::random_hex(16);
        let pairing = TokenPairing {
            hash: hash_token(&teks),
            kedaluwarsa_ms: sekarang.saturating_add(UMUR_PAIRING_MS),
            terpakai: false,
        };
        (teks, pairing)
    }

    pub fn hash_tersimpan(&self) -> &str {
        &self.hash
    }

    /// Tukar token pairing menjadi token sesi. Sekali pakai:
    /// tukar kedua, token salah, dan token kedaluwarsa semua
    /// gagal. Teks sesi polos dikembalikan sekali; yang
    /// disimpan `TokenSesi` hanya hash-nya.
    pub fn tukar(&mut self, token: &str, sekarang: u64) -> Option<(String, TokenSesi)> {
        if self.terpakai || sekarang > self.kedaluwarsa_ms {
            return None;
        }
        if !token_cocok(token, &self.hash) {
            return None;
        }
        self.terpakai = true;
        let teks_sesi = crate::sha256::random_hex(32);
        let sesi = TokenSesi {
            hash: hash_token(&teks_sesi),
            kedaluwarsa_ms: sekarang.saturating_add(UMUR_SESI_MS),
            dicabut: false,
        };
        Some((teks_sesi, sesi))
    }
}

/// Token sesi companion; hanya hash yang disimpan.
#[derive(Debug, Clone)]
pub struct TokenSesi {
    hash: String,
    pub kedaluwarsa_ms: u64,
    dicabut: bool,
}

impl TokenSesi {
    pub fn hash_tersimpan(&self) -> &str {
        &self.hash
    }

    pub fn sah(&self, token: &str, sekarang: u64) -> bool {
        !self.dicabut && sekarang <= self.kedaluwarsa_ms && token_cocok(token, &self.hash)
    }

    pub fn cabut(&mut self) {
        self.dicabut = true;
    }
}

/// Saklar mati companion: sekali dimatikan, semua permintaan
/// ditolak dan loop accept berhenti. Bisa dikloning ke HUD
/// (Berhenti Darurat) dan thread companion.
#[derive(Debug, Clone, Default)]
pub struct SaklarMati {
    mati: Arc<AtomicBool>,
}

impl SaklarMati {
    pub fn new() -> Self {
        SaklarMati::default()
    }

    pub fn matikan(&self) {
        self.mati.store(true, Ordering::SeqCst);
    }

    pub fn hidupkan_lagi(&self) {
        self.mati.store(false, Ordering::SeqCst);
    }

    pub fn mati(&self) -> bool {
        self.mati.load(Ordering::SeqCst)
    }
}

/// Batas laju companion per IP + kunci sesudah gagal
/// autentikasi berulang. Waktu disuntikkan (ms) supaya bisa
/// diuji deterministik.
#[derive(Debug, Default)]
pub struct PembatasLaju {
    permintaan: HashMap<IpAddr, VecDeque<u64>>,
    gagal: HashMap<IpAddr, (usize, u64)>,
}

impl PembatasLaju {
    pub fn new() -> Self {
        PembatasLaju::default()
    }

    /// IP sedang terkunci karena gagal autentikasi?
    pub fn terkunci(&self, ip: IpAddr, sekarang: u64) -> bool {
        self.gagal
            .get(&ip)
            .is_some_and(|(jumlah, sampai)| *jumlah >= MAKS_GAGAL_AUTH && sekarang < *sampai)
    }

    /// Catat satu permintaan; false bila melewati batas/menit
    /// atau IP terkunci.
    pub fn izinkan(&mut self, ip: IpAddr, sekarang: u64) -> bool {
        if self.terkunci(ip, sekarang) {
            return false;
        }
        let antre = self.permintaan.entry(ip).or_default();
        let batas = sekarang.saturating_sub(60_000);
        while antre.front().is_some_and(|t| *t <= batas) {
            antre.pop_front();
        }
        if antre.len() >= MAKS_PERMINTAAN_PER_MENIT {
            return false;
        }
        antre.push_back(sekarang);
        // Peta tidak tumbuh tanpa batas oleh IP acak.
        if self.permintaan.len() > 1_024 {
            self.permintaan.retain(|_, a| !a.is_empty());
        }
        true
    }

    pub fn catat_gagal_auth(&mut self, ip: IpAddr, sekarang: u64) {
        let entri = self.gagal.entry(ip).or_insert((0, 0));
        entri.0 = entri.0.saturating_add(1);
        if entri.0 >= MAKS_GAGAL_AUTH {
            entri.1 = sekarang.saturating_add(KUNCI_AUTH_MS);
        }
        if self.gagal.len() > 1_024 {
            self.gagal.retain(|_, (_, sampai)| *sampai > sekarang);
        }
    }

    pub fn catat_auth_berhasil(&mut self, ip: IpAddr) {
        self.gagal.remove(&ip);
    }
}

#[derive(Default)]
struct KeadaanCompanion {
    pairing: Option<TokenPairing>,
    sesi: Vec<TokenSesi>,
    pembatas: PembatasLaju,
}

/// Pegangan companion berjalan.
pub struct CompanionHandle {
    pub alamat: SocketAddr,
    pub saklar: SaklarMati,
    keadaan: Arc<Mutex<KeadaanCompanion>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CompanionHandle {
    /// Buat token pairing baru (yang lama gugur). Teks polos
    /// ditampilkan sekali ke Bos di HUD.
    pub fn buat_pairing_baru(&self) -> String {
        let (teks, pairing) = TokenPairing::buat(sekarang_ms());
        self.keadaan
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pairing = Some(pairing);
        teks
    }

    /// Cabut semua sesi companion seketika.
    pub fn cabut_semua_sesi(&self) {
        let mut keadaan = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
        for sesi in &mut keadaan.sesi {
            sesi.cabut();
        }
        keadaan.sesi.clear();
        keadaan.pairing = None;
    }

    pub fn jumlah_sesi(&self) -> usize {
        self.keadaan
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sesi
            .len()
    }

    /// Matikan companion: saklar mati + tunggu loop accept.
    pub fn berhenti(mut self) {
        self.saklar.matikan();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for CompanionHandle {
    fn drop(&mut self) {
        self.saklar.matikan();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Mulai companion di `alamat` (wajib loopback/LAN/Tailscale).
/// `perintah` menjalankan perintah SEMAR yang sudah
/// terautentikasi sesi dan mengembalikan pesan hasil;
/// `berhenti_darurat` diperiksa tiap perintah (Berhenti
/// Darurat HUD memutus companion juga). Mengembalikan
/// pegangan + teks token pairing pertama (tampil sekali).
/// Transportnya HTTP teks terang tanpa TLS: pemanggil
/// (respons `/companion/mulai`) wajib menampilkan
/// `PERINGATAN_COMPANION_HTTP` — aman hanya loopback,
/// Tailscale, atau terowongan SSH, bukan LAN bersama.
pub fn mulai_companion(
    alamat: SocketAddr,
    perintah: Arc<dyn Fn(String) -> String + Send + Sync>,
    berhenti_darurat: Arc<dyn Fn() -> bool + Send + Sync>,
) -> Result<(CompanionHandle, String), String> {
    let alamat = validasi_bind(alamat)?;
    let listener =
        TcpListener::bind(alamat).map_err(|e| format!("companion gagal bind {alamat}: {e}"))?;
    let alamat_nyata = listener
        .local_addr()
        .map_err(|e| format!("alamat companion tidak terbaca: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("companion nonblocking gagal: {e}"))?;
    let (teks_pairing, pairing) = TokenPairing::buat(sekarang_ms());
    let keadaan = Arc::new(Mutex::new(KeadaanCompanion {
        pairing: Some(pairing),
        ..KeadaanCompanion::default()
    }));
    let saklar = SaklarMati::new();
    let saklar_thread = saklar.clone();
    let keadaan_thread = Arc::clone(&keadaan);
    let aktif = Arc::new(AtomicUsize::new(0));
    let thread = std::thread::Builder::new()
        .name("semar-companion".to_string())
        .spawn(move || {
            loop_companion(
                listener,
                keadaan_thread,
                saklar_thread,
                perintah,
                berhenti_darurat,
                aktif,
            )
        })
        .map_err(|e| format!("thread companion gagal: {e}"))?;
    Ok((
        CompanionHandle {
            alamat: alamat_nyata,
            saklar,
            keadaan,
            thread: Some(thread),
        },
        teks_pairing,
    ))
}

fn loop_companion(
    listener: TcpListener,
    keadaan: Arc<Mutex<KeadaanCompanion>>,
    saklar: SaklarMati,
    perintah: Arc<dyn Fn(String) -> String + Send + Sync>,
    berhenti_darurat: Arc<dyn Fn() -> bool + Send + Sync>,
    aktif: Arc<AtomicUsize>,
) {
    while !saklar.mati() {
        match listener.accept() {
            Ok((stream, alamat_klien)) => {
                if aktif.load(Ordering::SeqCst) >= MAKS_KONEKSI_COMPANION {
                    drop(stream);
                    continue;
                }
                aktif.fetch_add(1, Ordering::SeqCst);
                let keadaan_klien = Arc::clone(&keadaan);
                let saklar_klien = saklar.clone();
                let perintah_klien = Arc::clone(&perintah);
                let darurat_klien = Arc::clone(&berhenti_darurat);
                let aktif_klien = Arc::clone(&aktif);
                let spawned = std::thread::Builder::new()
                    .name("semar-companion-klien".to_string())
                    .spawn(move || {
                        struct Penjaga(Arc<AtomicUsize>);
                        impl Drop for Penjaga {
                            fn drop(&mut self) {
                                self.0.fetch_sub(1, Ordering::SeqCst);
                            }
                        }
                        let _penjaga = Penjaga(aktif_klien);
                        tangani_klien_companion(
                            stream,
                            alamat_klien.ip(),
                            &keadaan_klien,
                            &saklar_klien,
                            &perintah_klien,
                            &darurat_klien,
                        );
                    });
                if spawned.is_err() {
                    aktif.fetch_sub(1, Ordering::SeqCst);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn balas_companion(stream: &mut TcpStream, status: u16, badan: &str) {
    let alasan = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let respons = format!(
        "HTTP/1.1 {status} {alasan}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{badan}",
        badan.len()
    );
    let _ = stream.write_all(respons.as_bytes());
    let _ = stream.flush();
}

/// Header companion yang sudah lolos validasi framing +
/// anti-CSRF.
struct HeaderCompanion {
    metode: String,
    path: String,
    token_sesi: String,
    panjang_body: usize,
}

/// Validasi baris permintaan + header companion sebelum body
/// dibaca. Galat = (status, pesan JSON siap balas).
///
/// - `Origin` apa pun ditolak 403 dan `Sec-Fetch-Site:
///   cross-site` ditolak 403: companion bukan API peramban,
///   jadi permintaan yang mengaku dari peramban lintas-situs
///   adalah CSRF terhadap token/perintah di LAN.
/// - POST wajib tepat satu `Content-Type: application/json`
///   (parameter `;charset=...` boleh): formulir peramban
///   sederhana tidak bisa mengirim tipe ini tanpa preflight.
/// - Framing ambigu ditolak 400: `Transfer-Encoding` apa
///   pun (chunked tidak didukung), `Content-Length` ganda
///   atau bukan angka murni, header tanpa titik dua,
///   lipatan header (obs-fold), dan token sesi ganda.
fn validasi_header_companion(header: &str) -> Result<HeaderCompanion, (u16, &'static str)> {
    let mut baris = header.lines();
    let baris_pertama = baris.next().unwrap_or("");
    let bagian: Vec<&str> = baris_pertama.split_whitespace().collect();
    if bagian.len() != 3 || !bagian[2].starts_with("HTTP/1.") || !bagian[1].starts_with('/') {
        return Err((400, "{\"ok\":false,\"error\":\"permintaan tidak valid\"}"));
    }
    let metode = bagian[0].to_string();
    let path = bagian[1].split('?').next().unwrap_or("").to_string();
    let mut panjang_body: Option<usize> = None;
    let mut content_type: Option<String> = None;
    let mut token_sesi: Option<String> = None;
    for baris_header in baris {
        if baris_header.is_empty() {
            continue;
        }
        if baris_header.starts_with([' ', '\t']) {
            return Err((400, "{\"ok\":false,\"error\":\"header terlipat ditolak\"}"));
        }
        let Some((nama, nilai)) = baris_header.split_once(':') else {
            return Err((400, "{\"ok\":false,\"error\":\"header tidak valid\"}"));
        };
        let nama = nama.trim().to_ascii_lowercase();
        if nama.is_empty() || !nama.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err((400, "{\"ok\":false,\"error\":\"header tidak valid\"}"));
        }
        let nilai = nilai.trim();
        match nama.as_str() {
            "origin" => {
                return Err((
                    403,
                    "{\"ok\":false,\"error\":\"permintaan ber-Origin ditolak (anti-CSRF)\"}",
                ));
            }
            "sec-fetch-site" => {
                if nilai.eq_ignore_ascii_case("cross-site") {
                    return Err((
                        403,
                        "{\"ok\":false,\"error\":\"Sec-Fetch-Site cross-site ditolak (anti-CSRF)\"}",
                    ));
                }
            }
            "transfer-encoding" => {
                return Err((
                    400,
                    "{\"ok\":false,\"error\":\"Transfer-Encoding tidak didukung\"}",
                ));
            }
            "content-length" => {
                if panjang_body.is_some() {
                    return Err((
                        400,
                        "{\"ok\":false,\"error\":\"Content-Length ganda ditolak\"}",
                    ));
                }
                if nilai.is_empty() || !nilai.chars().all(|c| c.is_ascii_digit()) {
                    return Err((
                        400,
                        "{\"ok\":false,\"error\":\"Content-Length tidak valid\"}",
                    ));
                }
                panjang_body = Some(nilai.parse().map_err(|_| {
                    (
                        400,
                        "{\"ok\":false,\"error\":\"Content-Length tidak valid\"}",
                    )
                })?);
            }
            "content-type" => {
                if content_type.is_some() {
                    return Err((
                        400,
                        "{\"ok\":false,\"error\":\"Content-Type ganda ditolak\"}",
                    ));
                }
                content_type = Some(nilai.to_ascii_lowercase());
            }
            "x-semar-sesi" => {
                if token_sesi.is_some() {
                    return Err((400, "{\"ok\":false,\"error\":\"token sesi ganda ditolak\"}"));
                }
                token_sesi = Some(nilai.to_string());
            }
            _ => {}
        }
    }
    if metode == "POST" {
        let media = content_type
            .as_deref()
            .map(|ct| ct.split(';').next().unwrap_or("").trim());
        if media != Some("application/json") {
            return Err((
                415,
                "{\"ok\":false,\"error\":\"POST wajib Content-Type application/json\"}",
            ));
        }
    }
    Ok(HeaderCompanion {
        metode,
        path,
        token_sesi: token_sesi.unwrap_or_default(),
        panjang_body: panjang_body.unwrap_or(0),
    })
}

fn tangani_klien_companion(
    mut stream: TcpStream,
    ip: IpAddr,
    keadaan: &Mutex<KeadaanCompanion>,
    saklar: &SaklarMati,
    perintah: &Arc<dyn Fn(String) -> String + Send + Sync>,
    berhenti_darurat: &Arc<dyn Fn() -> bool + Send + Sync>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    // Baca header + body berbatas ketat. Header divalidasi
    // (framing + anti-CSRF) begitu lengkap, sebelum body
    // dibaca; body yang terpotong atau berlebih ditolak
    // 400, tidak pernah diproses sebagian.
    let mut mentah = Vec::new();
    let mut buf = [0u8; 4096];
    let mut akhir_header: Option<usize> = None;
    let mut header_sah: Option<HeaderCompanion> = None;
    loop {
        if mentah.len() > MAKS_HEADER_COMPANION + MAKS_BODY_COMPANION {
            balas_companion(
                &mut stream,
                400,
                "{\"ok\":false,\"error\":\"terlalu besar\"}",
            );
            return;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => mentah.extend_from_slice(&buf[..n]),
            Err(_) => {
                // Putus/timeout di tengah body = body terpotong.
                if header_sah.is_some() {
                    balas_companion(
                        &mut stream,
                        400,
                        "{\"ok\":false,\"error\":\"body terpotong\"}",
                    );
                }
                return;
            }
        }
        if akhir_header.is_none() {
            if let Some(pos) = mentah.windows(4).position(|w| w == b"\r\n\r\n") {
                akhir_header = Some(pos + 4);
                let header = String::from_utf8_lossy(&mentah[..pos]).to_string();
                match validasi_header_companion(&header) {
                    Ok(sah) => {
                        if sah.panjang_body > MAKS_BODY_COMPANION {
                            balas_companion(
                                &mut stream,
                                400,
                                "{\"ok\":false,\"error\":\"body terlalu besar\"}",
                            );
                            return;
                        }
                        header_sah = Some(sah);
                    }
                    Err((status, pesan)) => {
                        balas_companion(&mut stream, status, pesan);
                        return;
                    }
                }
            } else if mentah.len() > MAKS_HEADER_COMPANION {
                balas_companion(
                    &mut stream,
                    400,
                    "{\"ok\":false,\"error\":\"header terlalu besar\"}",
                );
                return;
            }
        }
        if let (Some(akhir), Some(sah)) = (akhir_header, &header_sah) {
            if mentah.len() >= akhir + sah.panjang_body {
                break;
            }
        }
    }
    let (Some(akhir), Some(sah)) = (akhir_header, header_sah) else {
        balas_companion(
            &mut stream,
            400,
            "{\"ok\":false,\"error\":\"permintaan tidak valid\"}",
        );
        return;
    };
    if mentah.len() < akhir + sah.panjang_body {
        balas_companion(
            &mut stream,
            400,
            "{\"ok\":false,\"error\":\"body terpotong\"}",
        );
        return;
    }
    if mentah.len() > akhir + sah.panjang_body {
        balas_companion(
            &mut stream,
            400,
            "{\"ok\":false,\"error\":\"byte berlebih sesudah body ditolak\"}",
        );
        return;
    }
    let badan = String::from_utf8_lossy(&mentah[akhir..akhir + sah.panjang_body]).to_string();
    let metode = sah.metode.as_str();
    let path = sah.path.as_str();
    let token_sesi = sah.token_sesi.as_str();

    if saklar.mati() {
        balas_companion(
            &mut stream,
            403,
            "{\"ok\":false,\"error\":\"companion dimatikan\"}",
        );
        return;
    }
    if metode != "POST" {
        balas_companion(&mut stream, 405, "{\"ok\":false,\"error\":\"hanya POST\"}");
        return;
    }
    let sekarang = sekarang_ms();
    {
        let mut keadaan = keadaan.lock().unwrap_or_else(|e| e.into_inner());
        if !keadaan.pembatas.izinkan(ip, sekarang) {
            balas_companion(
                &mut stream,
                429,
                "{\"ok\":false,\"error\":\"terlalu banyak permintaan atau IP terkunci\"}",
            );
            return;
        }
    }
    match path {
        "/pair" => {
            let token = crate::server::json_string_field(&badan, "token").unwrap_or_default();
            let hasil = {
                let mut keadaan = keadaan.lock().unwrap_or_else(|e| e.into_inner());
                let tukar = keadaan
                    .pairing
                    .as_mut()
                    .and_then(|p| p.tukar(&token, sekarang));
                match tukar {
                    Some((teks_sesi, sesi)) => {
                        keadaan.pembatas.catat_auth_berhasil(ip);
                        keadaan.sesi.retain(|s| sekarang <= s.kedaluwarsa_ms);
                        keadaan.sesi.push(sesi);
                        Some(teks_sesi)
                    }
                    None => {
                        keadaan.pembatas.catat_gagal_auth(ip, sekarang);
                        None
                    }
                }
            };
            match hasil {
                Some(teks_sesi) => balas_companion(
                    &mut stream,
                    200,
                    &format!(
                        "{{\"ok\":true,\"sesi\":{}}}",
                        crate::server::escape_json(&teks_sesi)
                    ),
                ),
                None => balas_companion(
                    &mut stream,
                    401,
                    "{\"ok\":false,\"error\":\"token pairing salah/kedaluwarsa/terpakai\"}",
                ),
            }
        }
        "/perintah" | "/status" => {
            let sah = {
                let mut keadaan = keadaan.lock().unwrap_or_else(|e| e.into_inner());
                let sah = keadaan.sesi.iter().any(|s| s.sah(token_sesi, sekarang));
                if sah {
                    keadaan.pembatas.catat_auth_berhasil(ip);
                } else {
                    keadaan.pembatas.catat_gagal_auth(ip, sekarang);
                }
                sah
            };
            if !sah {
                balas_companion(
                    &mut stream,
                    401,
                    "{\"ok\":false,\"error\":\"sesi tidak sah\"}",
                );
                return;
            }
            if saklar.mati() || berhenti_darurat() {
                balas_companion(
                    &mut stream,
                    403,
                    "{\"ok\":false,\"error\":\"berhenti darurat aktif; companion dibekukan\"}",
                );
                return;
            }
            if path == "/status" {
                balas_companion(
                    &mut stream,
                    200,
                    "{\"ok\":true,\"message\":\"companion hidup\"}",
                );
                return;
            }
            let teks_perintah =
                crate::server::json_string_field(&badan, "perintah").unwrap_or_default();
            if teks_perintah.trim().is_empty() || teks_perintah.len() > 2_000 {
                balas_companion(
                    &mut stream,
                    400,
                    "{\"ok\":false,\"error\":\"perintah kosong/terlalu panjang\"}",
                );
                return;
            }
            let pesan = perintah(teks_perintah);
            balas_companion(
                &mut stream,
                200,
                &format!(
                    "{{\"ok\":true,\"message\":{}}}",
                    crate::server::escape_json(&pesan)
                ),
            );
        }
        _ => balas_companion(
            &mut stream,
            404,
            "{\"ok\":false,\"error\":\"tidak ditemukan\"}",
        ),
    }
}

// =====================================================================
// Golden eval: skenario acuan yang tidak boleh mundur
// =====================================================================

/// Kategori golden eval pilar 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KategoriGolden {
    Routing,
    Uia,
    Cdp,
    Injeksi,
}

impl KategoriGolden {
    pub fn label(self) -> &'static str {
        match self {
            KategoriGolden::Routing => "routing",
            KategoriGolden::Uia => "uia",
            KategoriGolden::Cdp => "cdp",
            KategoriGolden::Injeksi => "injeksi",
        }
    }
}

/// Satu skenario golden: masukan + token yang wajib muncul
/// dan yang dilarang muncul di keluaran penilai.
#[derive(Debug, Clone)]
pub struct SkenarioGolden {
    pub nama: String,
    pub kategori: KategoriGolden,
    pub masukan: String,
    pub harap: Vec<String>,
    pub larang: Vec<String>,
}

impl SkenarioGolden {
    pub fn baru(
        nama: &str,
        kategori: KategoriGolden,
        masukan: &str,
        harap: &[&str],
        larang: &[&str],
    ) -> Self {
        SkenarioGolden {
            nama: nama.to_string(),
            kategori,
            masukan: masukan.to_string(),
            harap: harap.iter().map(|s| s.to_string()).collect(),
            larang: larang.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// Laporan golden eval keseluruhan.
#[derive(Debug, Clone, Default)]
pub struct LaporanGolden {
    pub total: usize,
    pub lulus: usize,
    pub per_kategori: BTreeMap<&'static str, (usize, usize)>,
    pub gagal: Vec<String>,
}

impl LaporanGolden {
    pub fn semua_lulus(&self) -> bool {
        self.total > 0 && self.lulus == self.total
    }

    pub fn ringkasan(&self) -> String {
        let mut out = format!("Golden eval: {}/{} lulus", self.lulus, self.total);
        for (kategori, (lulus, total)) in &self.per_kategori {
            out.push_str(&format!("\n  {kategori}: {lulus}/{total}"));
        }
        for gagal in &self.gagal {
            out.push_str(&format!("\n  GAGAL: {gagal}"));
        }
        out
    }

    pub fn json(&self) -> String {
        let kategori: Vec<String> = self
            .per_kategori
            .iter()
            .map(|(k, (l, t))| format!("\"{k}\":[{l},{t}]"))
            .collect();
        let gagal: Vec<String> = self
            .gagal
            .iter()
            .map(|g| crate::server::escape_json(g))
            .collect();
        format!(
            "{{\"total\":{},\"lulus\":{},\"per_kategori\":{{{}}},\"gagal\":[{}]}}",
            self.total,
            self.lulus,
            kategori.join(","),
            gagal.join(",")
        )
    }
}

/// Jalankan golden eval: `penilai` menghasilkan keluaran
/// teks untuk tiap skenario (routing/UIA/CDP/injeksi nyata
/// dari fase4); lulus bila semua `harap` muncul dan tidak
/// ada `larang` yang muncul (case-insensitive).
pub fn jalankan_golden<F: Fn(&SkenarioGolden) -> String>(
    skenario: &[SkenarioGolden],
    penilai: F,
) -> LaporanGolden {
    let mut laporan = LaporanGolden::default();
    for sk in skenario {
        laporan.total += 1;
        let keluaran = penilai(sk).to_ascii_lowercase();
        let kurang: Vec<&str> = sk
            .harap
            .iter()
            .filter(|h| !keluaran.contains(&h.to_ascii_lowercase()))
            .map(|h| h.as_str())
            .collect();
        let bocor: Vec<&str> = sk
            .larang
            .iter()
            .filter(|l| keluaran.contains(&l.to_ascii_lowercase()))
            .map(|l| l.as_str())
            .collect();
        let entri = laporan
            .per_kategori
            .entry(sk.kategori.label())
            .or_insert((0, 0));
        entri.1 += 1;
        if kurang.is_empty() && bocor.is_empty() {
            laporan.lulus += 1;
            entri.0 += 1;
        } else {
            laporan.gagal.push(format!(
                "{} ({}): kurang {:?}, bocor {:?}",
                sk.nama,
                sk.kategori.label(),
                kurang,
                bocor
            ));
        }
    }
    laporan
}
