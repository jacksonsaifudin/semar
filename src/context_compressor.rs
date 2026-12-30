//! SEMAR v0.9.9 — Pemadat Konteks Prompt Hemat Token (Pure Rust).
//!
//! Memadatkan daftar potongan riwayat/memori agar muat dalam anggaran estimasi token
//! (`chars / 4`, pendekatan kasar; bukan jaminan jumlah token tokenizer model tertentu),
//! menghapus duplikat teks identik (normalisasi `\r\n` -> `\n`) dengan mempertahankan
//! kandidat berprioritas/relevansi lebih tinggi, serta menjaga urutan kronologis.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct PotonganKonteks {
    pub id_sumber: String,
    pub isi: String,
    pub prioritas: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilKompresiKonteks {
    pub teks_terpadat: String,
    pub estimasi_token_terpakai: usize,
    pub potongan_dipilih: usize,
    pub potongan_dibuang: usize,
}

fn fnv1a_64_norm_eol(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            i += 1;
            continue;
        }
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

fn tokenisasi_sederhana(teks: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    let mut kata = String::new();
    for ch in teks.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                kata.push(lc);
            }
        } else if !kata.is_empty() {
            if kata.chars().count() >= 2 {
                set.insert(std::mem::take(&mut kata));
            } else {
                kata.clear();
            }
        }
    }
    if kata.chars().count() >= 2 {
        set.insert(kata);
    }
    set
}

pub fn padatkan_konteks(
    kueri: &str,
    daftar: &[PotonganKonteks],
    anggaran_token: usize,
) -> HasilKompresiKonteks {
    if daftar.is_empty() || anggaran_token == 0 {
        return HasilKompresiKonteks {
            teks_terpadat: String::new(),
            estimasi_token_terpakai: 0,
            potongan_dipilih: 0,
            potongan_dibuang: daftar.len(),
        };
    }

    let kata_kueri = tokenisasi_sederhana(kueri);
    let max_idx = (daftar.len().saturating_sub(1)).max(1) as u64;

    // Tuple kandidat: (idx_asli, skor_konten, skor_total, estimasi_token)
    let mut seen_hash: HashMap<u64, usize> = HashMap::new();
    let mut kandidat: Vec<(usize, u32, u32, usize)> = Vec::with_capacity(daftar.len());
    let mut duplikat = 0usize;

    for (idx, pot) in daftar.iter().enumerate() {
        let isi_trim = pot.isi.trim();
        if isi_trim.is_empty() {
            duplikat += 1;
            continue;
        }
        let h = fnv1a_64_norm_eol(isi_trim.as_bytes());

        let kata_pot = tokenisasi_sederhana(isi_trim);
        let overlap = kata_kueri.intersection(&kata_pot).count() as u32;
        let skor_bobot = u32::from(pot.prioritas).saturating_mul(10);
        let skor_relevansi = overlap.saturating_mul(100);
        let skor_konten = skor_bobot.saturating_add(skor_relevansi);
        // Skor kebaruan proporsional `0..=50` agar riwayat >50 item tetap membedakan pesan terbaru
        let skor_baru = (((idx as u64) * 50) / max_idx) as u32;
        let skor_total = skor_konten.saturating_add(skor_baru);

        // Estimasi kasar token mencakup format `[id_sumber] isi` + pemisah "\n\n"
        let header_chars = pot.id_sumber.chars().count().saturating_add(3);
        let isi_chars = isi_trim.chars().count();
        let tok = header_chars
            .saturating_add(isi_chars)
            .saturating_add(2)
            .div_ceil(4);

        // Deduplikasi: hanya ganti kandidat lama jika prioritas+relevansi (`skor_konten`)
        // benar-benar lebih tinggi. Jika sama, pertahankan entri asli (menjaga ID sumber asli
        // sekaligus recency riwayat yang sudah sah).
        if let Some(&pos_lama) = seen_hash.get(&h) {
            duplikat += 1;
            if skor_konten > kandidat[pos_lama].1 {
                kandidat[pos_lama] = (idx, skor_konten, skor_total, tok);
            }
        } else {
            seen_hash.insert(h, kandidat.len());
            kandidat.push((idx, skor_konten, skor_total, tok));
        }
    }

    // Pilih skor total tertinggi; bila seri, utamakan indeks lebih baru (recency)
    kandidat.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(&a.0)));

    let mut terpilih: Vec<usize> = Vec::new();
    let mut token_terpakai = 0usize;
    let mut dibuang = duplikat;

    for (idx, _skor_konten, _skor_total, tok) in kandidat {
        if token_terpakai.saturating_add(tok) <= anggaran_token {
            token_terpakai = token_terpakai.saturating_add(tok);
            terpilih.push(idx);
        } else {
            dibuang += 1;
        }
    }

    // Kembalikan ke urutan kronologis asli agar alur percakapan tetap utuh
    terpilih.sort_unstable();

    let mut out = String::new();
    for &idx in &terpilih {
        let pot = &daftar[idx];
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push('[');
        out.push_str(&pot.id_sumber);
        out.push_str("] ");
        out.push_str(pot.isi.trim());
    }

    HasilKompresiKonteks {
        teks_terpadat: out,
        estimasi_token_terpakai: token_terpakai,
        potongan_dipilih: terpilih.len(),
        potongan_dibuang: dibuang,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_kompresi_dedup_dan_prioritas_ketat_token() {
        let daftar = vec![
            PotonganKonteks {
                id_sumber: "sys".to_string(),
                isi: "Versi SEMAR wajib tetap v0.9.9.".to_string(),
                prioritas: 255,
            },
            PotonganKonteks {
                id_sumber: "dup".to_string(),
                isi: "Versi SEMAR wajib tetap v0.9.9.".to_string(),
                prioritas: 100,
            },
            PotonganKonteks {
                id_sumber: "basa".to_string(),
                isi: "Cuaca hari ini sangat cerah berawan sepanjang sore di taman kota yang luas sekali.".to_string(),
                prioritas: 10,
            },
            PotonganKonteks {
                id_sumber: "mic".to_string(),
                isi: "Modul native_mic_win memakai Win32 waveInOpen 16kHz mono untuk Whisper lokal.".to_string(),
                prioritas: 80,
            },
        ];

        let res = padatkan_konteks("cara kerja waveInOpen mikrofon", &daftar, 48);
        assert!(res.teks_terpadat.contains("[sys]"));
        assert!(res.teks_terpadat.contains("[mic]"));
        assert!(!res.teks_terpadat.contains("[dup]"));
        assert!(res.estimasi_token_terpakai <= 48);
    }

    #[test]
    fn uji_dedup_crlf_id_panjang_dan_recency_riwayat_panjang() {
        let mut daftar: Vec<PotonganKonteks> = (0..80)
            .map(|i| PotonganKonteks {
                id_sumber: format!("M{i}"),
                isi: format!("pesan riwayat nomor {i}"),
                prioritas: 50,
            })
            .collect();
        daftar.push(PotonganKonteks {
            id_sumber: "dup_crlf".to_string(),
            isi: "pesan riwayat nomor 79\r\n".to_string(),
            prioritas: 50,
        });

        let res = padatkan_konteks("", &daftar, 12);
        assert_eq!(res.potongan_dipilih, 1);
        assert!(res.teks_terpadat.contains("[M79]"));
    }

    #[test]
    fn uji_dedup_mempertahankan_duplikat_berprioritas_lebih_tinggi() {
        let daftar = vec![
            PotonganKonteks {
                id_sumber: "lama_rendah".to_string(),
                isi: "Aturan Bos: selalu pakai suara robot pria.".to_string(),
                prioritas: 20,
            },
            PotonganKonteks {
                id_sumber: "baru_tinggi".to_string(),
                isi: "Aturan Bos: selalu pakai suara robot pria.".to_string(),
                prioritas: 250,
            },
        ];
        let res = padatkan_konteks("", &daftar, 32);
        assert_eq!(res.potongan_dipilih, 1);
        assert!(res.teks_terpadat.contains("[baru_tinggi]"));
    }
}
