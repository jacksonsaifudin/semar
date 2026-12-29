//! SEMAR v0.9.8 — Local Parallel Swarm Orchestrator (iGPU & Low-RAM Adaptive).
//!
//! Menjalankan beberapa sub-agen lokal secara paralel menggunakan bounded thread-pool
//! (`std::thread::scope`) tanpa runtime async berat, tanpa dependensi eksternal, dan
//! beradaptasi otomatis dengan profil RAM/iGPU pengguna agar laptop tidak hang/OOM.
//!
//! Fitur keamanan & keandalan:
//! - Pre-flight fail-closed: jika ada tugas `butuh_konfirmasi = true` dan `izin_destruktif = false`,
//!   seluruh batch berhenti sebelum satu pun thread pekerja dijalankan (0 efek samping parsial).
//! - Isolasi panik (`catch_unwind`): satu sub-agen yang panik tidak menjatuhkan proses SEMAR.
//! - Kill-switch instan (`PengendaliSwarm`) dengan dukungan `reset()` pasca-pemulihan.
//! - Anggaran token atomik (CAS loop) & batas waktu global ketat tanpa race condition.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Batas keras pekerja paralel agar tidak membebani sistem operasi.
pub const MAKS_PEKERJA_KERAS: usize = 8;

/// Peran fungsional tiap sub-agen di dalam Local Parallel Swarm SEMAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PeranAgenSwarm {
    RisetLokal,
    AnalisKode,
    EksekutorWorkflow,
    PenjagaKeamanan,
    PerangkumTermux,
}

/// Satu unit tugas yang akan dieksekusi oleh sub-agen dalam swarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TugasSwarm {
    pub id: String,
    pub peran: PeranAgenSwarm,
    pub deskripsi: String,
    /// Semakin besar angka, semakin tinggi prioritasnya (0..=255).
    pub prioritas: u8,
    pub estimasi_token: u64,
    pub butuh_konfirmasi: bool,
}

/// Anggaran sumber daya swarm yang disesuaikan dengan profil hardware (iGPU vs dGPU).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnggaranSwarm {
    pub maks_pekerja_paralel: usize,
    pub maks_total_tugas: usize,
    /// `0` berarti tanpa batas token; nilai `> 0` menegakkan kuota token atomik ketat.
    pub batas_token_total: u64,
    /// `0` berarti tanpa batas waktu global; nilai `> 0` menegakkan deadline global.
    pub batas_waktu_global_detik: u64,
}

impl Default for AnggaranSwarm {
    fn default() -> Self {
        Self::untuk_profil_igpu(8)
    }
}

impl AnggaranSwarm {
    /// Menghitung anggaran pekerja paralel yang aman untuk laptop berbasis iGPU sesuai kapasitas RAM.
    pub fn untuk_profil_igpu(ram_gb: u64) -> Self {
        let cpu_tersedia = thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2);
        let target_pekerja = if ram_gb <= 8 {
            2
        } else if ram_gb <= 16 {
            4
        } else {
            6
        };
        let maks_pekerja = target_pekerja
            .min(cpu_tersedia)
            .clamp(1, MAKS_PEKERJA_KERAS);
        Self {
            maks_pekerja_paralel: maks_pekerja,
            maks_total_tugas: if ram_gb <= 8 { 16 } else { 32 },
            batas_token_total: 12_000,
            batas_waktu_global_detik: 90,
        }
    }
}

/// Pengendali pembatalan lintas-thread (kill-switch) untuk swarm yang sedang berjalan.
#[derive(Debug, Clone, Default)]
pub struct PengendaliSwarm {
    dibatalkan: Arc<AtomicBool>,
}

impl PengendaliSwarm {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Memicu penghentian darurat seluruh antrean tugas swarm yang belum dieksekusi.
    pub fn batalkan_semua(&self) {
        self.dibatalkan.store(true, Ordering::Release);
    }

    /// Mengembalikan status pengendali agar siap digunakan kembali setelah kondisi darurat selesai.
    pub fn reset(&self) {
        self.dibatalkan.store(false, Ordering::Release);
    }

    pub fn apakah_dibatalkan(&self) -> bool {
        self.dibatalkan.load(Ordering::Acquire)
    }
}

/// Kesalahan validasi pre-flight sebelum swarm berjalan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorSwarm {
    DaftarTugasKosong,
    MelebihiBatasTugas { diminta: usize, batas: usize },
    IdTugasTidakValid(String),
    IdTugasDuplikat(String),
    MenungguKonfirmasi { tugas_id: String, deskripsi: String },
}

impl fmt::Display for ErrorSwarm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DaftarTugasKosong => write!(f, "Daftar tugas swarm tidak boleh kosong"),
            Self::MelebihiBatasTugas { diminta, batas } => {
                write!(
                    f,
                    "Jumlah tugas ({diminta}) melebihi batas anggaran ({batas})"
                )
            }
            Self::IdTugasTidakValid(id) => write!(f, "ID tugas swarm tidak valid: {id}"),
            Self::IdTugasDuplikat(id) => write!(f, "ID tugas swarm duplikat: {id}"),
            Self::MenungguKonfirmasi {
                tugas_id,
                deskripsi,
            } => write!(
                f,
                "Tugas '{tugas_id}' ({deskripsi}) membutuhkan konfirmasi eksplisit"
            ),
        }
    }
}

impl std::error::Error for ErrorSwarm {}

/// Status akhir satu tugas di dalam swarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusTugasSwarm {
    Berhasil,
    Gagal(String),
    PanikTerisolasi,
    DibatalkanKillSwitch,
    DitolakBatasToken,
    DitolakBatasWaktu,
}

/// Output terstruktur dari satu tugas swarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilTugasSwarm {
    pub tugas_id: String,
    pub peran: PeranAgenSwarm,
    pub status: StatusTugasSwarm,
    pub keluaran: String,
    pub token_terpakai: u64,
    pub durasi_ms: u64,
}

/// Laporan sintesis deterministik seluruh eksekusi swarm (terurut berdasarkan `tugas_id`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaporanSwarm {
    pub hasil: BTreeMap<String, HasilTugasSwarm>,
    pub jumlah_berhasil: usize,
    pub jumlah_gagal_atau_batal: usize,
    pub total_token_terpakai: u64,
    pub durasi_total_ms: u64,
    pub pekerja_digunakan: usize,
}

impl LaporanSwarm {
    /// Format ringkasan satu paragraf siap kirim ke notifikasi HP melalui `termux_bridge`.
    pub fn ringkasan_termux(&self) -> String {
        format!(
            "SEMAR Swarm selesai: {}/{} berhasil, {} gagal/batal, {} token, {} ms ({} pekerja)",
            self.jumlah_berhasil,
            self.hasil.len(),
            self.jumlah_gagal_atau_batal,
            self.total_token_terpakai,
            self.durasi_total_ms,
            self.pekerja_digunakan
        )
    }
}

/// Output yang dikembalikan fungsi eksekutor untuk satu tugas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeluaranEksekutor {
    pub teks: String,
    pub token_aktual: u64,
}

fn validasi_id_tugas(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Orkestrator Local Parallel Swarm SEMAR v0.9.8.
#[derive(Debug, Clone)]
pub struct OrkestratorSwarm {
    anggaran: AnggaranSwarm,
}

impl Default for OrkestratorSwarm {
    fn default() -> Self {
        Self::baru(AnggaranSwarm::default())
    }
}

impl OrkestratorSwarm {
    pub fn baru(mut anggaran: AnggaranSwarm) -> Self {
        anggaran.maks_pekerja_paralel = anggaran.maks_pekerja_paralel.clamp(1, MAKS_PEKERJA_KERAS);
        anggaran.maks_total_tugas = anggaran.maks_total_tugas.max(1);
        Self { anggaran }
    }

    pub fn anggaran(&self) -> AnggaranSwarm {
        self.anggaran
    }

    /// Menjalankan batch tugas secara paralel terbatas dengan prioritas, anggaran token/waktu,
    /// isolasi panik, dan pre-flight fail-closed untuk tugas destruktif.
    pub fn jalankan_paralel<F>(
        &self,
        mut daftar_tugas: Vec<TugasSwarm>,
        izin_destruktif: bool,
        pengendali: &PengendaliSwarm,
        eksekutor: F,
    ) -> Result<LaporanSwarm, ErrorSwarm>
    where
        F: Fn(&TugasSwarm) -> Result<KeluaranEksekutor, String> + Sync,
    {
        if daftar_tugas.is_empty() {
            return Err(ErrorSwarm::DaftarTugasKosong);
        }
        if daftar_tugas.len() > self.anggaran.maks_total_tugas {
            return Err(ErrorSwarm::MelebihiBatasTugas {
                diminta: daftar_tugas.len(),
                batas: self.anggaran.maks_total_tugas,
            });
        }

        // Validasi ID & Pre-flight check fail-closed sebelum spawn thread apa pun
        let mut id_unik: BTreeSet<&str> = BTreeSet::new();
        for tugas in &daftar_tugas {
            if !validasi_id_tugas(&tugas.id) {
                return Err(ErrorSwarm::IdTugasTidakValid(tugas.id.clone()));
            }
            if !id_unik.insert(tugas.id.as_str()) {
                return Err(ErrorSwarm::IdTugasDuplikat(tugas.id.clone()));
            }
            if tugas.butuh_konfirmasi && !izin_destruktif {
                return Err(ErrorSwarm::MenungguKonfirmasi {
                    tugas_id: tugas.id.clone(),
                    deskripsi: tugas.deskripsi.clone(),
                });
            }
        }

        // Urutkan deterministik: prioritas tertinggi dulu, tie-break berdasarkan ID abjad
        daftar_tugas.sort_by(|a, b| b.prioritas.cmp(&a.prioritas).then_with(|| a.id.cmp(&b.id)));

        let mulai_global = Instant::now();
        let batas_waktu = Duration::from_secs(self.anggaran.batas_waktu_global_detik);
        let jumlah_pekerja = self.anggaran.maks_pekerja_paralel.min(daftar_tugas.len());

        let antrean = Mutex::new(VecDeque::from(daftar_tugas));
        let hasil_map: Mutex<BTreeMap<String, HasilTugasSwarm>> = Mutex::new(BTreeMap::new());
        let token_global = AtomicU64::new(0);
        let eksekutor_ref = &eksekutor;
        let anggaran = self.anggaran;

        thread::scope(|s| {
            for _ in 0..jumlah_pekerja {
                s.spawn(|| loop {
                    let tugas = {
                        let mut guard = antrean
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.pop_front()
                    };
                    let Some(tugas) = tugas else {
                        break;
                    };

                    let mulai_tugas = Instant::now();
                    let hasil_satu = if pengendali.apakah_dibatalkan() {
                        HasilTugasSwarm {
                            tugas_id: tugas.id.clone(),
                            peran: tugas.peran,
                            status: StatusTugasSwarm::DibatalkanKillSwitch,
                            keluaran: String::new(),
                            token_terpakai: 0,
                            durasi_ms: 0,
                        }
                    } else if anggaran.batas_waktu_global_detik > 0
                        && mulai_global.elapsed() >= batas_waktu
                    {
                        HasilTugasSwarm {
                            tugas_id: tugas.id.clone(),
                            peran: tugas.peran,
                            status: StatusTugasSwarm::DitolakBatasWaktu,
                            keluaran: String::new(),
                            token_terpakai: 0,
                            durasi_ms: 0,
                        }
                    } else if !coba_pesan_token(
                        &token_global,
                        tugas.estimasi_token,
                        anggaran.batas_token_total,
                    ) {
                        HasilTugasSwarm {
                            tugas_id: tugas.id.clone(),
                            peran: tugas.peran,
                            status: StatusTugasSwarm::DitolakBatasToken,
                            keluaran: String::new(),
                            token_terpakai: 0,
                            durasi_ms: 0,
                        }
                    } else {
                        let res_panik =
                            panic::catch_unwind(AssertUnwindSafe(|| eksekutor_ref(&tugas)));
                        let durasi_ms =
                            u64::try_from(mulai_tugas.elapsed().as_millis()).unwrap_or(u64::MAX);
                        match res_panik {
                            Ok(Ok(kel)) => {
                                if anggaran.batas_token_total > 0 {
                                    sesuaikan_token(
                                        &token_global,
                                        tugas.estimasi_token,
                                        kel.token_aktual,
                                    );
                                }
                                HasilTugasSwarm {
                                    tugas_id: tugas.id.clone(),
                                    peran: tugas.peran,
                                    status: StatusTugasSwarm::Berhasil,
                                    keluaran: kel.teks,
                                    token_terpakai: kel.token_aktual,
                                    durasi_ms,
                                }
                            }
                            Ok(Err(msg)) => {
                                if anggaran.batas_token_total > 0 {
                                    sesuaikan_token(&token_global, tugas.estimasi_token, 0);
                                }
                                HasilTugasSwarm {
                                    tugas_id: tugas.id.clone(),
                                    peran: tugas.peran,
                                    status: StatusTugasSwarm::Gagal(msg),
                                    keluaran: String::new(),
                                    token_terpakai: 0,
                                    durasi_ms,
                                }
                            }
                            Err(_) => {
                                if anggaran.batas_token_total > 0 {
                                    sesuaikan_token(&token_global, tugas.estimasi_token, 0);
                                }
                                HasilTugasSwarm {
                                    tugas_id: tugas.id.clone(),
                                    peran: tugas.peran,
                                    status: StatusTugasSwarm::PanikTerisolasi,
                                    keluaran: String::new(),
                                    token_terpakai: 0,
                                    durasi_ms,
                                }
                            }
                        }
                    };

                    let mut map = hasil_map
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    map.insert(hasil_satu.tugas_id.clone(), hasil_satu);
                });
            }
        });

        let hasil = match hasil_map.into_inner() {
            Ok(m) => m,
            Err(poisoned) => poisoned.into_inner(),
        };

        let mut jumlah_berhasil = 0usize;
        let mut jumlah_gagal_atau_batal = 0usize;
        let mut total_token_terpakai = 0u64;
        for h in hasil.values() {
            if h.status == StatusTugasSwarm::Berhasil {
                jumlah_berhasil += 1;
            } else {
                jumlah_gagal_atau_batal += 1;
            }
            total_token_terpakai = total_token_terpakai.saturating_add(h.token_terpakai);
        }

        Ok(LaporanSwarm {
            hasil,
            jumlah_berhasil,
            jumlah_gagal_atau_batal,
            total_token_terpakai,
            durasi_total_ms: u64::try_from(mulai_global.elapsed().as_millis()).unwrap_or(u64::MAX),
            pekerja_digunakan: jumlah_pekerja,
        })
    }
}

/// Memesan kuota token secara atomik (CAS loop) tanpa race condition.
/// Jika `batas > 0`, tugas dengan `diminta == 0` tetap ditolak apabila kuota global sudah terlampaui.
fn coba_pesan_token(counter: &AtomicU64, diminta: u64, batas: u64) -> bool {
    if batas == 0 {
        return true;
    }
    let mut saat_ini = counter.load(Ordering::Acquire);
    if diminta == 0 {
        return saat_ini <= batas;
    }
    loop {
        let berikut = saat_ini.saturating_add(diminta);
        if berikut > batas {
            return false;
        }
        match counter.compare_exchange_weak(saat_ini, berikut, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return true,
            Err(nilai_baru) => saat_ini = nilai_baru,
        }
    }
}

/// Menyesuaikan penghitung token global berdasarkan perbedaan estimasi vs aktual.
fn sesuaikan_token(counter: &AtomicU64, estimasi: u64, aktual: u64) {
    if aktual > estimasi {
        counter.fetch_add(aktual - estimasi, Ordering::AcqRel);
    } else if estimasi > aktual {
        let selisih = estimasi - aktual;
        let mut saat_ini = counter.load(Ordering::Acquire);
        loop {
            let baru = saat_ini.saturating_sub(selisih);
            match counter.compare_exchange_weak(saat_ini, baru, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => break,
                Err(v) => saat_ini = v,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tugas(id: &str, prio: u8, token: u64, konfirmasi: bool) -> TugasSwarm {
        TugasSwarm {
            id: id.to_string(),
            peran: PeranAgenSwarm::RisetLokal,
            deskripsi: format!("Tugas {id}"),
            prioritas: prio,
            estimasi_token: token,
            butuh_konfirmasi: konfirmasi,
        }
    }

    #[test]
    fn uji_swarm_paralel_dan_isolasi_panik() {
        let ork = OrkestratorSwarm::baru(AnggaranSwarm {
            maks_pekerja_paralel: 2,
            maks_total_tugas: 10,
            batas_token_total: 5_000,
            batas_waktu_global_detik: 30,
        });
        let ctrl = PengendaliSwarm::baru();

        let daftar = vec![
            tugas("t_ok_1", 10, 100, false),
            tugas("t_panik", 20, 100, false),
            tugas("t_ok_2", 5, 150, false),
        ];

        let lap = ork
            .jalankan_paralel(daftar, false, &ctrl, |t| {
                if t.id == "t_panik" {
                    panic!("simulasi bug sub-agen");
                }
                Ok(KeluaranEksekutor {
                    teks: format!("selesai:{}", t.id),
                    token_aktual: t.estimasi_token,
                })
            })
            .expect("swarm harus menyelesaikan tugas lain walau 1 panik");

        assert_eq!(lap.jumlah_berhasil, 2);
        assert_eq!(lap.jumlah_gagal_atau_batal, 1);
        assert_eq!(lap.total_token_terpakai, 250);
        assert_eq!(
            lap.hasil.get("t_panik").map(|h| &h.status),
            Some(&StatusTugasSwarm::PanikTerisolasi)
        );
        assert!(lap.ringkasan_termux().contains("2/3 berhasil"));
    }

    #[test]
    fn uji_preflight_konfirmasi_dan_batas_token_deterministik() {
        // Pekerja = 1 untuk menguji urutan prioritas & kuota token secara 100% deterministik (anti-flaky)
        let ork = OrkestratorSwarm::baru(AnggaranSwarm {
            maks_pekerja_paralel: 1,
            maks_total_tugas: 10,
            batas_token_total: 300,
            batas_waktu_global_detik: 30,
        });
        let ctrl = PengendaliSwarm::baru();

        let err = ork
            .jalankan_paralel(vec![tugas("hapus", 10, 50, true)], false, &ctrl, |_| {
                Ok(KeluaranEksekutor {
                    teks: String::new(),
                    token_aktual: 0,
                })
            })
            .expect_err("wajib berhenti pre-flight");
        assert!(matches!(err, ErrorSwarm::MenungguKonfirmasi { .. }));

        let lap = ork
            .jalankan_paralel(
                vec![
                    tugas("b_lebih", 10, 200, false),
                    tugas("a_besar", 50, 250, false),
                ],
                true,
                &ctrl,
                |t| {
                    Ok(KeluaranEksekutor {
                        teks: t.id.clone(),
                        token_aktual: t.estimasi_token,
                    })
                },
            )
            .expect("eksekusi swarm gagal");

        assert_eq!(lap.jumlah_berhasil, 1);
        assert_eq!(
            lap.hasil.get("a_besar").map(|h| &h.status),
            Some(&StatusTugasSwarm::Berhasil)
        );
        assert_eq!(
            lap.hasil.get("b_lebih").map(|h| &h.status),
            Some(&StatusTugasSwarm::DitolakBatasToken)
        );
    }

    #[test]
    fn uji_kill_switch_dan_reset() {
        let ork = OrkestratorSwarm::default();
        let ctrl = PengendaliSwarm::baru();
        ctrl.batalkan_semua();

        let lap1 = ork
            .jalankan_paralel(vec![tugas("t1", 10, 0, false)], false, &ctrl, |_| {
                Ok(KeluaranEksekutor {
                    teks: "tidak boleh jalan".to_string(),
                    token_aktual: 0,
                })
            })
            .expect("swarm harus mengembalikan laporan batal");

        assert_eq!(lap1.jumlah_berhasil, 0);
        assert_eq!(
            lap1.hasil.get("t1").map(|h| &h.status),
            Some(&StatusTugasSwarm::DibatalkanKillSwitch)
        );

        // Setelah reset(), pengendali bisa digunakan kembali
        ctrl.reset();
        let lap2 = ork
            .jalankan_paralel(vec![tugas("t2", 10, 0, false)], false, &ctrl, |t| {
                Ok(KeluaranEksekutor {
                    teks: t.id.clone(),
                    token_aktual: 0,
                })
            })
            .expect("swarm setelah reset harus sukses");
        assert_eq!(lap2.jumlah_berhasil, 1);
    }
}
