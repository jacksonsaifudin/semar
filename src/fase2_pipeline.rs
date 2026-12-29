//! Pipeline Terpadu SEMAR Fase 2 v2 (100% Pure Rust, nol dependensi crate eksternal).
//! Perbaikan audit:
//! - Tambahan `reset_darurat()` + siaran SSE `"siaga"`
//! - Auto-increment `sukses_count` + simpan atomik setiap kali skill lokal berhasil
//! - Validasi non-kosong pada `pemicu` dan `kode_sukses` di `distilasi_dari_guru`

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::self_debug_loop::{
    jalankan_self_debug_loop, PelaksanaSandbox, PembuatPatchKode, VonisLoopKode,
};
use crate::skill_distill::{cari_skill_terbaik, simpan_skill, BahasaSkill, SkillFile};
use crate::sse_hub::BrokerSse;
use crate::voice_gate::{evaluasi_gerbang, KeputusanGerbang, ModeKeamanan, TingkatRisiko};
use crate::wake_word::{HasilWake, MesinWake};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasilPipelineFase2 {
    BerhentiDaruratDipicu,
    MenungguPerintahDiJendela,
    Diabaikan(&'static str),
    DitolakKeamanan(String),
    SkillLokalBerhasil {
        skill_id: String,
        percobaan: u32,
        artefak: Option<String>,
    },
    PerluGuruAi {
        perintah: String,
    },
    GagalEksekusi(String),
}

pub struct MesinFase2 {
    pub wake: MesinWake,
    pub mode_keamanan: ModeKeamanan,
    pub ambang_suara: f32,
    pub profil_suara_bos: Option<[f32; 16]>,
    pub katalog_skill: Vec<SkillFile>,
    pub folder_skill: PathBuf,
    pub berhenti_darurat: AtomicBool,
    pub sse: BrokerSse,
}

impl MesinFase2 {
    pub fn baru(folder_skill: PathBuf, mode_keamanan: ModeKeamanan) -> Self {
        Self {
            wake: MesinWake::baru(),
            mode_keamanan,
            ambang_suara: 0.78,
            profil_suara_bos: None,
            katalog_skill: Vec::new(),
            folder_skill,
            berhenti_darurat: AtomicBool::new(false),
            sse: BrokerSse::baru(),
        }
    }

    pub fn reset_darurat(&mut self) {
        self.berhenti_darurat.store(false, Ordering::SeqCst);
        self.sse
            .siarkan_status_avatar("siaga", "Berhenti Darurat direset; SEMAR siap");
    }

    pub fn proses_suara<P, M>(
        &mut self,
        transkrip: &str,
        vektor_suara: Option<&[f32]>,
        sekarang: Instant,
        pelaksana: &mut P,
        perbaiki: &mut M,
    ) -> HasilPipelineFase2
    where
        P: PelaksanaSandbox,
        M: PembuatPatchKode,
    {
        let hasil_wake = self.wake.evaluasi_ucapan(transkrip, sekarang);
        let perintah = match hasil_wake {
            HasilWake::BerhentiDarurat => {
                self.berhenti_darurat.store(true, Ordering::SeqCst);
                self.sse
                    .siarkan_status_avatar("darurat", "Berhenti Darurat diaktifkan");
                return HasilPipelineFase2::BerhentiDaruratDipicu;
            }
            HasilWake::BukaJendelaPerintah => {
                self.sse.siarkan_status_avatar("mendengar", "Ya, Bos?");
                return HasilPipelineFase2::MenungguPerintahDiJendela;
            }
            HasilWake::AbaikanGemaSendiri => {
                return HasilPipelineFase2::Diabaikan("gema suara sendiri")
            }
            HasilWake::AbaikanBukanPanggilan => {
                return HasilPipelineFase2::Diabaikan("bukan panggilan")
            }
            HasilWake::SelaanPengguna { perintah } | HasilWake::PerintahSiap { perintah } => {
                perintah
            }
        };

        if self.berhenti_darurat.load(Ordering::SeqCst) {
            return HasilPipelineFase2::DitolakKeamanan("Berhenti Darurat masih aktif".to_string());
        }

        let profil_ref = self.profil_suara_bos.as_ref().map(|a| a.as_slice());
        match evaluasi_gerbang(
            self.mode_keamanan,
            true,
            TingkatRisiko::Berisiko,
            profil_ref,
            vektor_suara,
            self.ambang_suara,
        ) {
            KeputusanGerbang::Jalankan => {}
            KeputusanGerbang::TolakSuaraAsing { skor, ambang } => {
                self.sse
                    .siarkan_status_avatar("siaga", "Suara tidak cocok dengan profil Bos");
                return HasilPipelineFase2::DitolakKeamanan(format!(
                    "suara asing ditolak (skor {skor:.2} < ambang {ambang:.2})"
                ));
            }
        }

        if let Some((skill, _skor)) = cari_skill_terbaik(&perintah, &self.katalog_skill) {
            let skill_id = skill.id.clone();
            let kode_awal = skill.kode_template.clone();
            let ext_wajib = skill.validator_ekstensi.clone();
            self.sse
                .siarkan_status_avatar("berpikir", &format!("Menjalankan skill lokal {skill_id}"));

            let laporan = jalankan_self_debug_loop(
                &perintah,
                kode_awal,
                3,
                ext_wajib.as_deref(),
                &self.berhenti_darurat,
                pelaksana,
                perbaiki,
            );
            return match laporan.vonis {
                VonisLoopKode::Berhasil { percobaan, artefak } => {
                    // Perbarui kode terverifikasi & naikkan skor sukses skill di disk
                    if let Some(s) = self.katalog_skill.iter_mut().find(|s| s.id == skill_id) {
                        s.sukses_count = s.sukses_count.saturating_add(1);
                        if percobaan > 1 {
                            s.kode_template = laporan.kode_final;
                        }
                        let _ = simpan_skill(&self.folder_skill, s);
                    }
                    self.sse
                        .siarkan_status_avatar("selesai", &format!("Skill {skill_id} berhasil"));
                    HasilPipelineFase2::SkillLokalBerhasil {
                        skill_id,
                        percobaan,
                        artefak,
                    }
                }
                VonisLoopKode::DibatalkanDarurat => HasilPipelineFase2::BerhentiDaruratDipicu,
                VonisLoopKode::GagalBatasIterasi { galat_terakhir, .. } => {
                    self.sse
                        .siarkan_status_avatar("gagal", "Eksekusi skill gagal");
                    HasilPipelineFase2::GagalEksekusi(galat_terakhir)
                }
            };
        }

        self.sse
            .siarkan_status_avatar("berpikir", "Meneruskan ke guru kepintaran");
        HasilPipelineFase2::PerluGuruAi { perintah }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn distilasi_dari_guru(
        &mut self,
        id: &str,
        nama: &str,
        pemicu: Vec<String>,
        bahasa: BahasaSkill,
        sumber_guru: &str,
        validator_ekstensi: Option<String>,
        kode_sukses: String,
    ) -> Result<PathBuf, String> {
        let pemicu_bersih: Vec<String> = pemicu
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        if pemicu_bersih.is_empty() {
            return Err("pemicu skill tidak boleh kosong".to_string());
        }
        if kode_sukses.trim().is_empty() {
            return Err("kode template skill tidak boleh kosong".to_string());
        }

        let skill = SkillFile {
            id: id.to_string(),
            nama: nama.to_string(),
            versi: 1,
            pemicu: pemicu_bersih,
            bahasa,
            sumber_guru: sumber_guru.to_string(),
            validator_ekstensi,
            sukses_count: 1,
            kode_template: kode_sukses,
        };
        let path = simpan_skill(&self.folder_skill, &skill)?;
        self.katalog_skill.retain(|s| s.id != skill.id);
        self.katalog_skill.push(skill);
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::self_debug_loop::HasilEksekusi;

    struct DummyRunner;
    impl PelaksanaSandbox for DummyRunner {
        fn jalankan(&mut self, kode: &str) -> Result<HasilEksekusi, String> {
            if kode.contains("OK") {
                Ok(HasilEksekusi {
                    exit_code: 0,
                    stdout: "done".into(),
                    stderr: String::new(),
                    artefak_terbentuk: Some("video.mp4".into()),
                })
            } else {
                Ok(HasilEksekusi {
                    exit_code: 1,
                    stdout: String::new(),
                    stderr: "syntax error".into(),
                    artefak_terbentuk: None,
                })
            }
        }
    }

    struct DummyFixer;
    impl PembuatPatchKode for DummyFixer {
        fn perbaiki_kode(&mut self, _t: &str, _l: &str, _e: &str) -> Result<String, String> {
            Ok("```js\n// OK\n```".into())
        }
    }

    #[test]
    fn self_heal_menyimpan_kode_terperbaiki_dan_reset_darurat_bekerja() {
        let dir = std::env::temp_dir().join(format!("semar_f2_v2_{}", std::process::id()));
        let mut mesin = MesinFase2::baru(dir.clone(), ModeKeamanan::TerkunciSuaraBos);
        let bos = [0.5_f32; 16];
        mesin.profil_suara_bos = Some(bos);

        let _ = mesin
            .distilasi_dari_guru(
                "iklan_kopi",
                "Render Video Kopi",
                vec!["buat video kopi".into()],
                BahasaSkill::JavaScript,
                "guru",
                Some("mp4".into()),
                "broken()".into(),
            )
            .expect("simpan skill gagal");

        let mut runner = DummyRunner;
        let mut fixer = DummyFixer;
        let res = mesin.proses_suara(
            "Semar, buat video kopi",
            Some(&bos),
            Instant::now(),
            &mut runner,
            &mut fixer,
        );
        assert!(matches!(
            res,
            HasilPipelineFase2::SkillLokalBerhasil { percobaan: 2, .. }
        ));
        // Kode hasil auto-fix tersimpan kembali ke skill sehingga eksekusi berikutnya langsung sukses di percobaan 1!
        let res2 = mesin.proses_suara(
            "Semar, buat video kopi",
            Some(&bos),
            Instant::now(),
            &mut runner,
            &mut fixer,
        );
        assert!(matches!(
            res2,
            HasilPipelineFase2::SkillLokalBerhasil { percobaan: 1, .. }
        ));

        assert_eq!(
            mesin.proses_suara(
                "Semar berhenti",
                Some(&bos),
                Instant::now(),
                &mut runner,
                &mut fixer
            ),
            HasilPipelineFase2::BerhentiDaruratDipicu
        );
        mesin.reset_darurat();
        assert!(!mesin.berhenti_darurat.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
