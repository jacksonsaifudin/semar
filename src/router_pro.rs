//! Router model dengan pelacakan latensi EWMA dan circuit
//! breaker per kandidat (penyedia+model): kandidat yang gagal
//! 3 kali beruntun diistirahatkan 10 menit dan urutan failover
//! mengutamakan kandidat sehat tercepat. Kandidat yang sedang
//! istirahat tidak dibuang dari daftar — ia turun ke urutan
//! terakhir, jadi failover tetap punya jalan terakhir dan tidak
//! pernah menolak panggilan hanya karena semua sedang istirahat.
//!
//! Disambung ke failover `otak.rs`: urutan kandidat awal tetap
//! urutan konfigurasi (EWMA awal sama untuk semua), lalu hasil
//! tiap percobaan dicatat di sini untuk panggilan berikutnya.

use std::time::{Duration, Instant};

/// EWMA awal kandidat yang belum pernah dicoba (ms).
pub const EWMA_AWAL_MS: f64 = 800.0;
/// Kegagalan beruntun sebelum circuit breaker membuka.
pub const GAGAL_MAKS_BERUNTUN: u32 = 3;
/// Lama istirahat sesudah circuit breaker membuka.
pub const ISTIRAHAT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone)]
pub struct StatusProvider {
    pub nama: String,
    pub ewma_ms: f64,
    pub gagal_beruntun: u32,
    pub istirahat_sampai: Option<Instant>,
}

impl StatusProvider {
    pub fn baru(nama: impl Into<String>) -> Self {
        Self {
            nama: nama.into(),
            ewma_ms: EWMA_AWAL_MS,
            gagal_beruntun: 0,
            istirahat_sampai: None,
        }
    }

    pub fn tersedia(&self, sekarang: Instant) -> bool {
        match self.istirahat_sampai {
            Some(until) => sekarang >= until,
            None => true,
        }
    }

    /// Catat sukses: EWMA digeser ke latensi terukur dan
    /// hitungan gagal/circuit breaker direset.
    pub fn catat_sukses(&mut self, latensi_ms: f64) {
        self.gagal_beruntun = 0;
        self.istirahat_sampai = None;
        self.ewma_ms = 0.7 * self.ewma_ms + 0.3 * latensi_ms.max(1.0);
    }

    /// Catat gagal: 3 kali beruntun membuka circuit breaker
    /// (istirahat 10 menit dari kegagalan terakhir).
    pub fn catat_gagal(&mut self, sekarang: Instant) {
        self.gagal_beruntun = self.gagal_beruntun.saturating_add(1);
        if self.gagal_beruntun >= GAGAL_MAKS_BERUNTUN {
            self.istirahat_sampai = Some(sekarang + ISTIRAHAT);
        }
    }
}

/// Indeks kandidat yang tersedia, tercepat (EWMA terkecil)
/// dulu; urutan awal dipertahankan untuk EWMA yang sama.
pub fn urutan_provider_terbaik(daftar: &[StatusProvider], sekarang: Instant) -> Vec<usize> {
    let mut aktif: Vec<usize> = daftar
        .iter()
        .enumerate()
        .filter(|(_, p)| p.tersedia(sekarang))
        .map(|(i, _)| i)
        .collect();
    aktif.sort_by(|&a, &b| {
        daftar[a]
            .ewma_ms
            .partial_cmp(&daftar[b].ewma_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    aktif
}

/// Urutan failover lengkap: yang tersedia tercepat dulu, lalu
/// yang sedang istirahat (tetap dicoba sebagai jalan terakhir).
pub fn urutan_failover(daftar: &[StatusProvider], sekarang: Instant) -> Vec<usize> {
    let mut urut = urutan_provider_terbaik(daftar, sekarang);
    let mut istirahat: Vec<usize> = daftar
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.tersedia(sekarang))
        .map(|(i, _)| i)
        .collect();
    istirahat.sort_by(|&a, &b| {
        daftar[a]
            .ewma_ms
            .partial_cmp(&daftar[b].ewma_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    urut.append(&mut istirahat);
    urut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_breaker_mengistirahatkan_provider_gagal_3x() {
        let now = Instant::now();
        let mut daftar = vec![StatusProvider::baru("nvidia"), StatusProvider::baru("groq")];
        daftar[0].catat_gagal(now);
        daftar[0].catat_gagal(now);
        // Dua kali gagal belum istirahat.
        assert!(daftar[0].tersedia(now));
        daftar[0].catat_gagal(now);
        daftar[1].catat_sukses(210.0);

        assert_eq!(urutan_provider_terbaik(&daftar, now), vec![1]);
        // Failover lengkap tetap menyertakan yang istirahat di akhir.
        assert_eq!(urutan_failover(&daftar, now), vec![1, 0]);
        // Sesudah 10 menit ia tersedia lagi.
        let nanti = now + ISTIRAHAT;
        assert!(daftar[0].tersedia(nanti));
        assert_eq!(urutan_failover(&daftar, nanti).len(), 2);
    }

    #[test]
    fn ewma_mengutamakan_yang_tercepat_dan_sukses_mereset_gagal() {
        let now = Instant::now();
        let mut daftar = vec![
            StatusProvider::baru("lambat"),
            StatusProvider::baru("cepat"),
            StatusProvider::baru("belum-dicoba"),
        ];
        daftar[0].catat_sukses(4000.0);
        daftar[1].catat_gagal(now);
        daftar[1].catat_gagal(now);
        daftar[1].catat_sukses(100.0);
        assert_eq!(daftar[1].gagal_beruntun, 0);
        assert!(daftar[1].istirahat_sampai.is_none());
        // cepat (EWMA turun) < belum-dicoba (800) < lambat (naik).
        assert_eq!(urutan_provider_terbaik(&daftar, now), vec![1, 2, 0]);
    }

    #[test]
    fn urutan_awal_sama_dengan_urutan_konfigurasi() {
        let now = Instant::now();
        let daftar = vec![
            StatusProvider::baru("a"),
            StatusProvider::baru("b"),
            StatusProvider::baru("c"),
        ];
        assert_eq!(urutan_failover(&daftar, now), vec![0, 1, 2]);
    }
}
