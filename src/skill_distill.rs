//! Skill-File Distillation Engine v0.9.8 (nol dependensi crate eksternal).
//! Perbaikan v0.9.8: normalisasi CRLF Windows, checksum integritas FNV-1a 64-bit,
//! pembersihan `.tmp` saat gagal, dan filter stop-word Bahasa Indonesia.

use std::fs;
use std::path::{Component, Path, PathBuf};

const STOPWORDS_ID: &[&str] = &[
    "yang", "di", "ke", "dari", "dan", "atau", "untuk", "tolong", "coba", "saya", "aku", "ini",
    "itu",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BahasaSkill {
    JavaScript,
    Python,
    PowerShell,
    PilotAksi,
}

impl BahasaSkill {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::JavaScript => "javascript",
            Self::Python => "python",
            Self::PowerShell => "powershell",
            Self::PilotAksi => "pilot",
        }
    }

    pub fn parse_bahasa(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "javascript" | "js" => Some(Self::JavaScript),
            "python" | "py" => Some(Self::Python),
            "powershell" | "ps1" => Some(Self::PowerShell),
            "pilot" => Some(Self::PilotAksi),
            _ => None,
        }
    }
}

pub fn fnv1a_64_hex(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillFile {
    pub id: String,
    pub nama: String,
    pub versi: u32,
    pub pemicu: Vec<String>,
    pub bahasa: BahasaSkill,
    pub sumber_guru: String,
    pub validator_ekstensi: Option<String>,
    pub sukses_count: u32,
    pub kode_template: String,
}

impl SkillFile {
    pub fn to_wire(&self) -> String {
        let kode_norm = self.kode_template.replace("\r\n", "\n");
        let kode_final = if kode_norm.ends_with('\n') {
            kode_norm
        } else {
            format!("{kode_norm}\n")
        };
        let checksum = fnv1a_64_hex(kode_final.as_bytes());

        let mut out = String::new();
        out.push_str("SEMAR-SKILL-V1\n");
        out.push_str(&format!("id: {}\n", sanitize_header(&self.id)));
        out.push_str(&format!("nama: {}\n", sanitize_header(&self.nama)));
        out.push_str(&format!("versi: {}\n", self.versi));
        out.push_str(&format!(
            "pemicu: {}\n",
            self.pemicu
                .iter()
                .map(|p| sanitize_header(p))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        out.push_str(&format!("bahasa: {}\n", self.bahasa.as_str()));
        out.push_str(&format!(
            "sumber_guru: {}\n",
            sanitize_header(&self.sumber_guru)
        ));
        if let Some(ext) = &self.validator_ekstensi {
            out.push_str(&format!("validator_ekstensi: {}\n", sanitize_header(ext)));
        }
        out.push_str(&format!("sukses_count: {}\n", self.sukses_count));
        out.push_str(&format!("checksum: {checksum}\n"));
        out.push_str("---KODE---\n");
        out.push_str(&kode_final);
        out
    }

    pub fn from_wire(raw: &str) -> Result<Self, String> {
        let normalized = raw.replace("\r\n", "\n");
        let (header, kode) = normalized
            .split_once("---KODE---\n")
            .ok_or_else(|| "format skill tidak memiliki pemisah ---KODE---".to_string())?;
        let mut lines = header.lines();
        let magic = lines.next().unwrap_or("").trim();
        if magic != "SEMAR-SKILL-V1" {
            return Err(format!("header skill tidak dikenal: {magic}"));
        }

        let mut id = String::new();
        let mut nama = String::new();
        let mut versi: u32 = 1;
        let mut pemicu: Vec<String> = Vec::new();
        let mut bahasa: Option<BahasaSkill> = None;
        let mut sumber_guru = String::from("lokal");
        let mut validator_ekstensi: Option<String> = None;
        let mut sukses_count: u32 = 0;
        let mut checksum: Option<String> = None;

        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "id" => id = val.to_string(),
                    "nama" => nama = val.to_string(),
                    "versi" => versi = val.parse().unwrap_or(1),
                    "pemicu" => {
                        pemicu = val
                            .split(',')
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                    "bahasa" => bahasa = BahasaSkill::parse_bahasa(val),
                    "sumber_guru" => sumber_guru = val.to_string(),
                    "validator_ekstensi" if !val.is_empty() => {
                        validator_ekstensi = Some(val.to_string())
                    }
                    "sukses_count" => sukses_count = val.parse().unwrap_or(0),
                    "checksum" if !val.is_empty() => checksum = Some(val.to_ascii_lowercase()),
                    _ => {}
                }
            }
        }

        if let Some(expected) = checksum {
            let actual = fnv1a_64_hex(kode.as_bytes());
            if expected != actual {
                return Err(format!(
                    "checksum skill tidak cocok (korup/diubah): {expected} != {actual}"
                ));
            }
        }

        if !valid_skill_id(&id) {
            return Err("id skill tidak valid (hanya [a-z0-9_-], 1..=64 char)".to_string());
        }
        if nama.is_empty() {
            return Err("nama skill wajib diisi".to_string());
        }
        let bahasa = bahasa.ok_or_else(|| "bahasa skill tidak valid atau kosong".to_string())?;

        Ok(Self {
            id,
            nama,
            versi,
            pemicu,
            bahasa,
            sumber_guru,
            validator_ekstensi,
            sukses_count,
            kode_template: kode.to_string(),
        })
    }
}

fn sanitize_header(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn valid_skill_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn safe_skill_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_skill_id(id) {
        return Err("id skill mengandung karakter terlarang".to_string());
    }
    let rel = PathBuf::from(format!("{id}.semar-skill"));
    for comp in rel.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err("path traversal ditolak".to_string());
        }
    }
    Ok(dir.join(rel))
}

pub fn simpan_skill(dir: &Path, skill: &SkillFile) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("gagal membuat folder skill: {e}"))?;
    let target = safe_skill_path(dir, &skill.id)?;
    let tmp = dir.join(format!(".{}.{}.tmp", skill.id, std::process::id()));
    if let Err(e) = fs::write(&tmp, skill.to_wire()) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("gagal menulis tmp skill: {e}"));
    }
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("gagal memindahkan skill: {e}"));
    }
    Ok(target)
}

pub fn muat_semua_skill(dir: &Path) -> Vec<SkillFile> {
    let mut hasil = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return hasil,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("semar-skill") {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(skill) = SkillFile::from_wire(&raw) {
                    hasil.push(skill);
                }
            }
        }
    }
    hasil
}

fn tokenize_bermakna(teks: &str) -> Vec<String> {
    teks.to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 && !STOPWORDS_ID.contains(t))
        .map(|s| s.to_string())
        .collect()
}

pub fn cari_skill_terbaik<'a>(
    kueri: &str,
    katalog: &'a [SkillFile],
) -> Option<(&'a SkillFile, f32)> {
    let q_lower = kueri.to_ascii_lowercase();
    let q_tokens = tokenize_bermakna(&q_lower);
    if q_tokens.is_empty() {
        return None;
    }

    let mut terbaik: Option<(&'a SkillFile, f32)> = None;
    for skill in katalog {
        let mut skor: f32 = 0.0;
        for p in &skill.pemicu {
            if q_lower.contains(p.as_str()) {
                skor += 2.0;
            } else {
                let p_toks = tokenize_bermakna(p);
                let cocok = p_toks.iter().filter(|t| q_tokens.contains(t)).count();
                if !p_toks.is_empty() {
                    skor += (cocok as f32) / (p_toks.len() as f32);
                }
            }
        }
        if skor > 0.0 {
            let total = skor + (skill.sukses_count.min(20) as f32) * 0.02;
            if terbaik.is_none_or(|(_, best)| total > best) {
                terbaik = Some((skill, total));
            }
        }
    }
    terbaik.filter(|(_, s)| *s >= 0.75)
}
