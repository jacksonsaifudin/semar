//! Regresi v0.9.7: pilot multi-langkah Plan->Act->Verify->
//! Replan amplop label, checkpoint bergrup + undo tugas,
//! kill-switch Esc 2x/mouse (penilai murni), koordinat i32
//! origin negatif, output primer DXGI, geometri tangkapan.
//! Deterministik tanpa layar/Ollama; perilaku Windows nyata
//! (hook, DXGI, DPI) residu uji laptop pemilik.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use semar::command::{parse_command, Action};
use semar::daemon::{catat_pemicu_pertama, idle_dari_tick, PemicuBatalPilot, PenilaiKillSwitch};
use semar::dxgi::pilih_output;
use semar::otak::{HttpRequestSpec, Transport};
use semar::pilot::{KandidatUia, KlienVlm, KonfigPilot, KonfigVlm, SinyalUia};
use semar::pilot_runtime::{
    jalankan_rencana_pilot, validasi_patch_replan, HarapanLangkah, HasilKlikPilot, KandidatPilot,
    LangkahPilot, RencanaPilot, SumberPilot, TangkapanPilot,
};
use semar::server::parse_langkah_pilot;
use semar::transaksi::{
    frasa_batalkan_tugas, langkah_tanpa_kebalikan, pulihkan_snapshot_grup, rencana_pulih,
    Checkpoint, ClipboardSnapshot, LangkahPulih, SnapshotRingan, StatusPasca, TabSnapshot,
    TumpukanTransaksi, TTL_TRANSAKSI_MS,
};
use semar::visual2::{titik_dalam_layar_virtual, Mark, Rect2, RgbaImage};

// ---------------------------------------------------------------------
// Koordinat i32 + layar virtual + output primer
// ---------------------------------------------------------------------

#[test]
fn koordinat_negatif_terparse_dan_di_luar_rentang_ditolak() {
    let apps = BTreeSet::new();
    assert_eq!(
        parse_command("klik kiri -1920 100", &apps).unwrap(),
        Action::ClickMouse {
            button: semar::desktop::MouseButton::Left,
            count: 1,
            at: Some((-1920, 100)),
        }
    );
    assert!(parse_command("klik kiri -16385 0", &apps).is_err());
    assert!(parse_command("klik kiri 0 16385", &apps).is_err());
    assert!(parse_command("klik kiri --5 0", &apps).is_err());
    // Layar virtual origin (-1920,0) 3840x1080.
    let layar = (-1920, 0, 3840, 1080);
    assert!(titik_dalam_layar_virtual(-1920, 0, layar));
    assert!(titik_dalam_layar_virtual(1919, 1079, layar));
    assert!(!titik_dalam_layar_virtual(1920, 0, layar));
    assert!(!titik_dalam_layar_virtual(-1921, 0, layar));
    assert!(!titik_dalam_layar_virtual(0, 1080, layar));
}

#[test]
fn output_primer_identitas_dipilih_bukan_yang_pertama() {
    // Monitor kiri origin negatif terenumerasi pertama,
    // primer (memuat 0,0) kedua: primer menang.
    let calon = [(-1920, 0, 0, 1080, 1), (0, 0, 1920, 1080, 1)];
    assert_eq!(pilih_output(&calon), Some(1));
    // Primer rotasi non-identitas: monitor lain beridentitas
    // TIDAK dipilih diam-diam (frame-nya bukan primer);
    // pemanggil jatuh ke fallback GDI berlabel apa adanya.
    let calon = [(0, 0, 1920, 1080, 2), (-1920, 0, 0, 1080, 1)];
    assert_eq!(pilih_output(&calon), None);
    // Semua non-identitas: tidak ada pilihan (fallback GDI).
    let calon = [(0, 0, 1920, 1080, 3)];
    assert_eq!(pilih_output(&calon), None);
    assert_eq!(pilih_output(&[]), None);
}

#[test]
fn idle_tick_klik_sendiri_tidak_menunda_palsu() {
    // Tick OS masih tick klik sendiri: idle tidak diketahui.
    assert_eq!(idle_dari_tick(10_000, 9_000, Some(9_000)), None);
    // Input sungguhan sesudah klik kita: cooldown normal.
    assert_eq!(idle_dari_tick(10_000, 9_500, Some(9_000)), Some(500));
    assert_eq!(idle_dari_tick(10_000, 9_000, None), Some(1_000));
    // Wrapping modulo 2^32.
    assert_eq!(idle_dari_tick(100, u32::MAX - 49, None), Some(150));
}

// ---------------------------------------------------------------------
// Kill-switch penilai murni
// ---------------------------------------------------------------------

#[test]
fn esc_dua_kali_fisik_membatalkan_sintetis_tidak() {
    let mut penilai = PenilaiKillSwitch::new();
    // Esc 1x: tidak batal (aplikasi tetap menerima Esc-nya).
    assert_eq!(penilai.esc_tekan(1_000, false, false), None);
    penilai.esc_lepas(false, false);
    // Esc kedua dalam 600 ms: batal tugas.
    assert_eq!(
        penilai.esc_tekan(1_400, false, false),
        Some(PemicuBatalPilot::EscDuaKali)
    );
    // Auto-repeat tanpa lepas tidak dihitung dua kali.
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(penilai.esc_tekan(0, false, false), None);
    assert_eq!(penilai.esc_tekan(100, false, false), None);
    assert_eq!(penilai.esc_tekan(200, false, false), None);
    // Esc sintetis (injected / penanda SEMAR) tidak membatalkan.
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(penilai.esc_tekan(0, true, false), None);
    penilai.esc_lepas(true, false);
    assert_eq!(penilai.esc_tekan(100, false, true), None);
    penilai.esc_lepas(false, true);
    assert_eq!(penilai.esc_tekan(200, false, false), None);
    // Jendela lewat: Esc berikutnya jadi Esc pertama baru.
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(penilai.esc_tekan(0, false, false), None);
    penilai.esc_lepas(false, false);
    assert_eq!(penilai.esc_tekan(601, false, false), None);
}

#[test]
fn mouse_fisik_ambil_alih_gerakan_kecil_dan_sendiri_tidak() {
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(penilai.mouse_tombol(true, false), None);
    assert_eq!(penilai.mouse_tombol(false, true), None);
    assert_eq!(
        penilai.mouse_tombol(false, false),
        Some(PemicuBatalPilot::MouseTombol)
    );
    // Gerakan kecil: cooldown saja, bukan batal.
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(penilai.mouse_gerak(0, 0, 0, false, false, None), None);
    assert_eq!(penilai.mouse_gerak(100, 40, 0, false, false, None), None);
    assert_eq!(penilai.mouse_gerak(200, 80, 0, false, false, None), None);
    // Akumulasi >=350 px dalam 600 ms: batal.
    assert_eq!(
        penilai.mouse_gerak(300, 430, 0, false, false, None),
        Some(PemicuBatalPilot::MouseGerak)
    );
    // Gerakan menuju posisi kursor sintetis SEMAR yang
    // diharapkan tidak pernah membatalkan tugas sendiri.
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(
        penilai.mouse_gerak(0, 0, 0, false, false, Some((900, 0))),
        None
    );
    assert_eq!(
        penilai.mouse_gerak(100, 900, 0, false, false, Some((900, 0))),
        None
    );
    // Injected/penanda SEMAR: tidak dihitung.
    assert_eq!(penilai.mouse_gerak(200, 0, 0, true, false, None), None);
    assert_eq!(penilai.mouse_gerak(300, 900, 0, false, true, None), None);
}

// ---------------------------------------------------------------------
// Rencana, amplop label, parser server
// ---------------------------------------------------------------------

fn langkah(label: &str, harapan: HarapanLangkah) -> LangkahPilot {
    LangkahPilot {
        tujuan: format!("klik {label}"),
        target_label: label.to_string(),
        harapan,
        kebalikan_label: None,
        alternatif_label: None,
    }
}

#[test]
fn rencana_maks_delapan_dan_patch_di_luar_amplop_ditolak_utuh() {
    let rencana = RencanaPilot {
        langkah: (0..9)
            .map(|i| langkah(&format!("L{i}"), HarapanLangkah::WilayahBerubah))
            .collect(),
    };
    assert!(rencana.validasi().is_err());
    let rencana = RencanaPilot {
        langkah: vec![LangkahPilot {
            alternatif_label: Some("TabAlternatif".to_string()),
            ..langkah("Tab", HarapanLangkah::LabelMuncul("Simpan".to_string()))
        }],
    };
    let amplop = rencana.amplop_label();
    assert!(amplop.contains(&"Tab".to_string()));
    assert!(amplop.contains(&"TabAlternatif".to_string()));
    // Patch label di luar rencana asli: ditolak utuh.
    let patch = vec![langkah("Hapus", HarapanLangkah::WilayahBerubah)];
    assert!(validasi_patch_replan(&patch, &amplop).is_err());
    let patch = vec![langkah("TabAlternatif", HarapanLangkah::WilayahBerubah)];
    assert!(validasi_patch_replan(&patch, &amplop).is_ok());
}

#[test]
fn parser_langkah_server_ketat() {
    let rencana = parse_langkah_pilot(
        r#"{"langkah":[{"target":"Buka","harapan":"label_muncul","harapan_label":"Tab","kebalikan":"Tutup"},{"target":"Tab","alternatif":"Tab2"}]}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(rencana.langkah.len(), 2);
    assert_eq!(
        rencana.langkah[0].harapan,
        HarapanLangkah::LabelMuncul("Tab".to_string())
    );
    assert_eq!(rencana.langkah[0].kebalikan_label.as_deref(), Some("Tutup"));
    // Tanpa field langkah: rencana lama.
    assert!(parse_langkah_pilot(r#"{"tujuan":"klik Simpan"}"#).is_none());
    // Field asing, nilai bukan string, harapan tak dikenal,
    // label_muncul tanpa harapan_label: ditolak.
    for buruk in [
        r#"{"langkah":[{"target":"A","shell":"rm"}]}"#,
        r#"{"langkah":[{"target":3}]}"#,
        r#"{"langkah":[{"target":"A","harapan":"terbang"}]}"#,
        r#"{"langkah":[{"target":"A","harapan":"label_muncul"}]}"#,
        r#"{"langkah":[{"tujuan":"tanpa target"}]}"#,
        r#"{"langkah":[]}"#,
    ] {
        assert!(
            matches!(parse_langkah_pilot(buruk), Some(Err(_))),
            "{buruk}"
        );
    }
    // Sembilan langkah ditolak.
    let sembilan = format!(
        "{{\"langkah\":[{}]}}",
        (0..9)
            .map(|i| format!("{{\"target\":\"L{i}\"}}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    assert!(matches!(parse_langkah_pilot(&sembilan), Some(Err(_))));
}

// ---------------------------------------------------------------------
// Checkpoint bergrup + undo tugas (logika tumpukan/pulih)
// ---------------------------------------------------------------------

fn checkpoint_grup(grup: Option<u64>, label: &str) -> Checkpoint {
    Checkpoint {
        id: 0,
        label: "click_mouse".to_string(),
        at_ms: 1_000,
        epoch: 0,
        aksi: vec![Action::ClickMouse {
            button: semar::desktop::MouseButton::Left,
            count: 1,
            at: Some((-100, 50)),
        }],
        sebelum: SnapshotRingan {
            clipboard: Some(ClipboardSnapshot::Terbaca("clip-awal".to_string())),
            tab: Some(TabSnapshot {
                app: "editor".to_string(),
                window_id: "2".to_string(),
                judul_hash: "hash".to_string(),
            }),
            ..SnapshotRingan::default()
        },
        sesudah: SnapshotRingan::default(),
        syarat: Vec::new(),
        vonis: StatusPasca::TidakTerukur,
        kebalikan: Vec::new(),
        grup,
        kebalikan_label: None,
        kompensasi_selesai: false,
        label_langkah: Some(label.to_string()),
    }
}

#[test]
fn grup_teratas_berurutan_diambil_selingan_ditolak() {
    let mut tumpukan = TumpukanTransaksi::new();
    tumpukan.dorong(checkpoint_grup(Some(7), "Buka"), 1_000);
    tumpukan.dorong(checkpoint_grup(Some(7), "Tab"), 1_000);
    let grup = tumpukan.ambil_grup_teratas(1_000, 0).unwrap();
    assert_eq!(grup.len(), 2);
    assert_eq!(grup[0].label_langkah.as_deref(), Some("Buka"));
    // Aksi lain di atas grup: undo tugas menolak.
    tumpukan.dorong(checkpoint_grup(Some(8), "Buka"), 1_000);
    tumpukan.dorong(checkpoint_grup(None, "lain"), 1_000);
    assert!(tumpukan.ambil_grup_teratas(1_000, 0).is_err());
    // Grup terselingi di tengah: menolak, tidak melompati.
    let mut tumpukan = TumpukanTransaksi::new();
    tumpukan.dorong(checkpoint_grup(Some(9), "Buka"), 1_000);
    tumpukan.dorong(checkpoint_grup(None, "sela"), 1_000);
    tumpukan.dorong(checkpoint_grup(Some(9), "Tab"), 1_000);
    assert!(tumpukan.ambil_grup_teratas(1_000, 0).is_err());
    assert!(frasa_batalkan_tugas(
        "Semar, tolong batalkan tugas terakhir."
    ));
    assert!(!frasa_batalkan_tugas("batalkan tugas terakhir lalu hapus"));
    assert!(!frasa_batalkan_tugas("batalkan langkah terakhir"));
}

#[test]
fn eviksi_tidak_membuang_separuh_grup_aktif() {
    let mut tumpukan = TumpukanTransaksi::new();
    for i in 0..20 {
        tumpukan.dorong(checkpoint_grup(Some(1), &format!("L{i}")), 1_000);
    }
    // Dorong grup aktif lagi saat penuh: entri grup aktif
    // tertua tidak dibuang diam-diam (melebihi batas).
    tumpukan.dorong(checkpoint_grup(Some(1), "baru"), 1_000);
    assert_eq!(tumpukan.len(), 21);
    assert_eq!(tumpukan.grup_tertua(), Some(1));
}

#[test]
fn rencana_pulih_grup_memulihkan_fokus_dan_clipboard() {
    let checkpoint = checkpoint_grup(Some(3), "Buka");
    let sekarang = SnapshotRingan {
        clipboard: Some(ClipboardSnapshot::Terbaca("clip-baru".to_string())),
        tab: Some(TabSnapshot {
            app: "chrome".to_string(),
            window_id: "1".to_string(),
            judul_hash: "lain".to_string(),
        }),
        ..SnapshotRingan::default()
    };
    let rencana = rencana_pulih(&checkpoint, &sekarang);
    assert!(rencana.contains(&LangkahPulih::Clipboard {
        teks: "clip-awal".to_string()
    }));
    assert!(rencana.contains(&LangkahPulih::FokusJendela {
        app: "editor".to_string(),
        window_id: "2".to_string()
    }));
}

// ---------------------------------------------------------------------
// Orkestrator rantai dengan sumber palsu
// ---------------------------------------------------------------------

struct TransportTidakYakin;
impl Transport for TransportTidakYakin {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        if spec.body.contains("\"images\"") {
            Ok((
                200,
                "{\"message\":{\"content\":\"{\\\"tidak_yakin\\\":true}\"}}".to_string(),
            ))
        } else {
            Ok((200, "{\"message\":{\"content\":\"ok\"}}".to_string()))
        }
    }
}

fn klien_tidak_yakin() -> KlienVlm {
    KlienVlm::new(
        KonfigVlm::default(),
        Arc::new(TransportTidakYakin) as Arc<dyn Transport>,
    )
}

/// Layar palsu berkeadaan label: klik label menerapkan
/// transisi (hapus label asal, tambah label baru).
struct SumberRantai {
    hadir: BTreeSet<String>,
    transisi: BTreeMap<String, Vec<String>>,
    klik: Vec<String>,
    warna: u8,
    origin_x: i32,
    pola: bool,
    rect_di_luar: bool,
    sudah_pindah: bool,
    penanda_panggilan: std::cell::Cell<u64>,
    sela_pada_panggilan: Option<u64>,
    sela_saat_klik: bool,
    sudah_disela: std::cell::Cell<bool>,
    geometri_berubah_setelah_klik: bool,
}

impl SumberRantai {
    fn new(hadir: &[&str], transisi: &[(&str, &[&str])]) -> Self {
        Self {
            hadir: hadir.iter().map(|s| s.to_string()).collect(),
            transisi: transisi
                .iter()
                .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
                .collect(),
            klik: Vec::new(),
            warna: 20,
            origin_x: 0,
            pola: true,
            rect_di_luar: false,
            sudah_pindah: false,
            penanda_panggilan: std::cell::Cell::new(0),
            sela_pada_panggilan: None,
            sela_saat_klik: false,
            sudah_disela: std::cell::Cell::new(false),
            geometri_berubah_setelah_klik: false,
        }
    }

    fn terapkan_klik(&mut self, label: &str) {
        self.klik.push(label.to_string());
        if self.sela_saat_klik {
            // Perintah lain menyela di tengah langkah ini.
            self.sudah_disela.set(true);
        }
        self.hadir.remove(label);
        if let Some(baru) = self.transisi.get(label).cloned() {
            for label_baru in baru {
                self.hadir.insert(label_baru);
            }
        }
        self.warna = self.warna.wrapping_add(60);
        if self.geometri_berubah_setelah_klik {
            self.origin_x = -320;
        }
    }
}

impl SumberPilot for SumberRantai {
    fn tangkap(&mut self, _timeout_ms: u32) -> Result<TangkapanPilot, String> {
        let mut gambar = RgbaImage::filled(320, 200, [self.warna, 20, 28, 255]).unwrap();
        gambar.origin_x = self.origin_x;
        Ok(TangkapanPilot {
            gambar,
            dirty_native: None,
            sumber: if self.sudah_pindah { "gdi" } else { "dxgi" }.to_string(),
            capture_ms: 1.0,
        })
    }
    fn kandidat(&mut self, target_label: &str) -> (Option<KandidatPilot>, Option<SinyalUia>) {
        let kandidat = self.hadir.contains(target_label).then(|| KandidatPilot {
            kandidat: KandidatUia {
                label: target_label.to_string(),
                rect: if self.rect_di_luar && !self.sudah_pindah {
                    Rect2 {
                        x: 900,
                        y: 40,
                        w: 80,
                        h: 36,
                    }
                } else {
                    Rect2 {
                        x: 40,
                        y: 40,
                        w: 80,
                        h: 36,
                    }
                },
                skor_milli: 950,
                sumber: "uia".to_string(),
            },
            dom_index: None,
            pola_tersedia: self.pola,
        });
        let sinyal = SinyalUia {
            hash_pohon: self.hadir.iter().cloned().collect::<Vec<_>>().join(","),
            hash_elemen: target_label.to_string(),
            jumlah_elemen: self.hadir.len(),
        };
        (kandidat, Some(sinyal))
    }
    fn marks(&mut self, _gambar: &RgbaImage) -> Vec<Mark> {
        vec![Mark {
            id: 1,
            rect: Rect2 {
                x: 40,
                y: 40,
                w: 80,
                h: 36,
            },
            normalized: (0, 0, 0, 0),
            label: "tanda".to_string(),
            label_rect: None,
            score_milli: 900,
            sources: 1,
        }]
    }
    fn klik_koordinat(&mut self, _x: i32, _y: i32, label: &str) -> Result<HasilKlikPilot, String> {
        self.terapkan_klik(label);
        Ok(HasilKlikPilot {
            ringkasan: "klik".to_string(),
            checkpoint_id: Some(self.klik.len() as u64),
        })
    }
    fn klik_kandidat(&mut self, kandidat: &KandidatPilot) -> Result<HasilKlikPilot, String> {
        self.terapkan_klik(&kandidat.kandidat.label.clone());
        Ok(HasilKlikPilot {
            ringkasan: "klik kandidat".to_string(),
            checkpoint_id: Some(self.klik.len() as u64),
        })
    }
    fn idle_ms(&self) -> Option<u64> {
        Some(99_999)
    }
    fn ada_label(&mut self, label: &str) -> bool {
        self.hadir.contains(label)
    }
    fn penanda_sela(&self) -> (u64, u64, u64) {
        let panggilan = self.penanda_panggilan.get() + 1;
        self.penanda_panggilan.set(panggilan);
        let sela = self
            .sela_pada_panggilan
            .is_some_and(|batas| panggilan >= batas)
            || self.sudah_disela.get();
        // Penanda hanya digeser aksi luar tugas, bukan klik
        // sendiri: komponen ketiga tetap 0.
        (0, u64::from(sela), 0)
    }
    fn pindah_capture_layar_virtual(&mut self) -> bool {
        self.sudah_pindah = true;
        self.origin_x = -320;
        true
    }
}

fn konfig_cepat() -> KonfigPilot {
    KonfigPilot {
        maks_tanpa_progres: 2,
        tunggu_awal_ms: 1,
        ..KonfigPilot::default()
    }
}

fn jalankan_rantai(
    sumber: &mut SumberRantai,
    rencana: &RencanaPilot,
) -> semar::pilot_runtime::LaporanTugasPilot {
    jalankan_rencana_pilot(
        sumber,
        &klien_tidak_yakin(),
        rencana,
        42,
        konfig_cepat(),
        &|| false,
        &|| "berhenti_darurat",
        true,
        &mut |_| {},
    )
}

#[test]
fn rantai_tiga_langkah_label_muncul_selesai() {
    let mut sumber = SumberRantai::new(
        &["Buka"],
        &[
            ("Buka", &["Tab"][..]),
            ("Tab", &["Simpan"][..]),
            ("Simpan", &["Selesai"][..]),
        ],
    );
    let rencana = RencanaPilot {
        langkah: vec![
            langkah("Buka", HarapanLangkah::LabelMuncul("Tab".to_string())),
            langkah("Tab", HarapanLangkah::LabelMuncul("Simpan".to_string())),
            LangkahPilot {
                kebalikan_label: Some("Batal".to_string()),
                ..langkah("Simpan", HarapanLangkah::LabelMuncul("Selesai".to_string()))
            },
        ],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.klik, 3);
    assert_eq!(laporan.replan, 0);
    assert_eq!(sumber.klik, vec!["Buka", "Tab", "Simpan"]);
    assert!(laporan.langkah.iter().all(|l| l.selesai));
    assert!(!laporan.langkah[2].tidak_terpulihkan);
    assert!(laporan.langkah[0].tidak_terpulihkan);
    assert!(laporan.json().contains("\"kode_alasan\":\"selesai\""));
}

#[test]
fn langkah_tengah_gagal_replan_habis_langkah_ketiga_tidak_jalan() {
    let mut sumber = SumberRantai::new(&["Buka"], &[("Buka", &["Tab"][..])]);
    let rencana = RencanaPilot {
        langkah: vec![
            langkah("Buka", HarapanLangkah::LabelMuncul("Tab".to_string())),
            LangkahPilot {
                alternatif_label: Some("TabAlternatif".to_string()),
                ..langkah("Hilang", HarapanLangkah::LabelMuncul("Simpan".to_string()))
            },
            langkah("Simpan", HarapanLangkah::WilayahBerubah),
        ],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "replan_habis");
    assert_eq!(laporan.replan, 2);
    // Hanya klik langkah pertama; langkah ketiga tidak jalan.
    assert_eq!(sumber.klik, vec!["Buka"]);
    assert_eq!(laporan.langkah.len(), 2);
}

#[test]
fn klik_wilayah_berubah_harapan_tidak_berlaku_tidak_klik_ulang() {
    // Dialog salah: klik Buka memunculkan Salah, bukan Benar.
    let mut sumber = SumberRantai::new(&["Buka"], &[("Buka", &["Salah"][..])]);
    let rencana = RencanaPilot {
        langkah: vec![langkah(
            "Buka",
            HarapanLangkah::LabelMuncul("Benar".to_string()),
        )],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "gagal_verifikasi");
    assert_eq!(sumber.klik, vec!["Buka"]);
}

#[test]
fn disela_perintah_lain_di_antara_langkah_berhenti() {
    let mut sumber = SumberRantai::new(
        &["Buka"],
        &[("Buka", &["Tab"][..]), ("Tab", &["Simpan"][..])],
    );
    // Penanda berubah pada pemeriksaan sebelum langkah kedua.
    sumber.sela_pada_panggilan = Some(4);
    let rencana = RencanaPilot {
        langkah: vec![
            langkah("Buka", HarapanLangkah::LabelMuncul("Tab".to_string())),
            langkah("Tab", HarapanLangkah::LabelMuncul("Simpan".to_string())),
        ],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "disela");
    assert_eq!(sumber.klik, vec!["Buka"]);
}

#[test]
fn geometri_berubah_di_tengah_verifikasi_tidak_diklaim_sukses() {
    let mut sumber = SumberRantai::new(&["Buka"], &[("Buka", &["Tab"][..])]);
    sumber.geometri_berubah_setelah_klik = true;
    let rencana = RencanaPilot {
        langkah: vec![langkah(
            "Buka",
            HarapanLangkah::LabelMuncul("Tab".to_string()),
        )],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "gagal_verifikasi");
}

#[test]
fn kandidat_di_luar_tangkapan_tanpa_pola_pindah_gdi_lalu_klik() {
    let mut sumber = SumberRantai::new(&["Buka"], &[("Buka", &["Tab"][..])]);
    sumber.pola = false;
    sumber.rect_di_luar = true;
    let rencana = RencanaPilot {
        langkah: vec![langkah(
            "Buka",
            HarapanLangkah::LabelMuncul("Tab".to_string()),
        )],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(laporan.selesai, "{}", laporan.ringkasan());
    assert!(sumber.sudah_pindah);
    assert_eq!(laporan.sumber_capture, "gdi");
}

#[test]
fn batal_pengguna_dibedakan_dari_berhenti_darurat() {
    let mut sumber = SumberRantai::new(&["Buka"], &[]);
    let rencana = RencanaPilot {
        langkah: vec![langkah("Buka", HarapanLangkah::WilayahBerubah)],
    };
    let laporan = jalankan_rencana_pilot(
        &mut sumber,
        &klien_tidak_yakin(),
        &rencana,
        7,
        konfig_cepat(),
        &|| true,
        &|| "dibatalkan_pengguna",
        true,
        &mut |_| {},
    );
    assert_eq!(laporan.kode_alasan, "dibatalkan_pengguna");
    assert!(sumber.klik.is_empty());
}

// ---------------------------------------------------------------------
// Uji musuh koreksi: amplop patch, alias parser, undo grup
// sebagian, overflow kill-switch, klik ulang replan.
// ---------------------------------------------------------------------

#[test]
fn patch_alternatif_dan_kebalikan_di_luar_amplop_ditolak() {
    // Target patch di dalam amplop, tetapi alternatifnya label
    // asing: replan berikutnya akan mengklik di luar amplop.
    let amplop = vec!["Tab".to_string(), "TabAlternatif".to_string()];
    let patch = vec![LangkahPilot {
        alternatif_label: Some("Hapus".to_string()),
        ..langkah("Tab", HarapanLangkah::WilayahBerubah)
    }];
    assert!(validasi_patch_replan(&patch, &amplop).is_err());
    // Kebalikan asing akan diklik saat undo: juga di luar amplop.
    let patch = vec![LangkahPilot {
        kebalikan_label: Some("Hapus".to_string()),
        ..langkah("Tab", HarapanLangkah::WilayahBerubah)
    }];
    assert!(validasi_patch_replan(&patch, &amplop).is_err());
    // Alternatif/kebalikan yang memang di amplop tetap sah.
    let patch = vec![LangkahPilot {
        alternatif_label: Some("TabAlternatif".to_string()),
        kebalikan_label: Some("Tab".to_string()),
        ..langkah("Tab", HarapanLangkah::WilayahBerubah)
    }];
    assert!(validasi_patch_replan(&patch, &amplop).is_ok());
}

#[test]
fn parser_alias_dobel_dan_harapan_label_yatim_ditolak() {
    for buruk in [
        // Alias target+label: yang kedua tidak boleh menimpa diam-diam.
        r#"{"langkah":[{"target":"A","label":"B"}]}"#,
        r#"{"langkah":[{"tujuan":"a","goal":"b","target":"A"}]}"#,
        // harapan_label tanpa harapan label_muncul tidak boleh diabaikan.
        r#"{"langkah":[{"target":"A","harapan_label":"B"}]}"#,
        r#"{"langkah":[{"target":"A","harapan":"wilayah_berubah","harapan_label":"B"}]}"#,
        // Label berkode kontrol/tak terlihat ditolak.
        r#"{"langkah":[{"target":"A\u0000B"}]}"#,
        r#"{"langkah":[{"target":"A\u200bB"}]}"#,
    ] {
        assert!(
            matches!(parse_langkah_pilot(buruk), Some(Err(_))),
            "{buruk}"
        );
    }
}

#[test]
fn eviksi_membuang_grup_lama_utuh_bukan_separuh() {
    let mut tumpukan = TumpukanTransaksi::new();
    for i in 0..12 {
        tumpukan.dorong(checkpoint_grup(Some(7), &format!("A{i}")), 1_000);
    }
    for i in 0..8 {
        tumpukan.dorong(checkpoint_grup(Some(8), &format!("B{i}")), 1_000);
    }
    // Satu entri grup baru memaksa eviksi: grup 7 lama harus
    // hilang utuh, bukan tersisa 11 yang nanti diklaim utuh.
    tumpukan.dorong(checkpoint_grup(Some(9), "C0"), 1_000);
    let grup9 = tumpukan.ambil_grup_teratas(1_000, 0).unwrap();
    assert_eq!(grup9.len(), 1);
    let grup8 = tumpukan.ambil_grup_teratas(1_000, 0).unwrap();
    assert_eq!(grup8.len(), 8);
    // Grup 7 sudah dieviksi utuh: tidak ada sisa separuh.
    assert!(tumpukan.ambil_grup_teratas(1_000, 0).is_err());
}

#[test]
fn grup_kedaluwarsa_sebagian_ditolak_bukan_diklaim_utuh() {
    let mut tumpukan = TumpukanTransaksi::new();
    let mut lama = checkpoint_grup(Some(5), "Buka");
    lama.at_ms = 1_000;
    tumpukan.dorong(lama, 1_000);
    let mut baru = checkpoint_grup(Some(5), "Tab");
    baru.at_ms = 1_000 + TTL_TRANSAKSI_MS;
    tumpukan.dorong(baru, 1_000 + TTL_TRANSAKSI_MS);
    // Entri pertama kedaluwarsa, kedua masih segar: undo grup
    // harus menolak, bukan mengembalikan separuh grup.
    assert!(tumpukan
        .ambil_grup_teratas(1_001 + TTL_TRANSAKSI_MS, 0)
        .is_err());
}

#[test]
fn kill_switch_gerak_koordinat_ekstrem_tidak_overflow() {
    let mut penilai = PenilaiKillSwitch::new();
    assert_eq!(
        penilai.mouse_gerak(0, i32::MIN, 0, false, false, Some((i32::MAX, 0))),
        None
    );
    assert_eq!(
        penilai.mouse_gerak(100, i32::MAX, 0, false, false, None),
        Some(PemicuBatalPilot::MouseGerak)
    );
}

#[test]
fn replan_tidak_klik_ulang_sesudah_klik_terverifikasi_harapan_gagal() {
    // Klik Buka mengubah wilayah (dialog Salah) tetapi tombol
    // Buka tetap hadir: mengulang langkah akan mengklik tombol
    // yang sama kedua kali (toggle/submit ganda).
    let mut sumber = SumberRantai::new(&["Buka"], &[("Buka", &["Buka", "Salah"][..])]);
    let rencana = RencanaPilot {
        langkah: vec![LangkahPilot {
            alternatif_label: Some("Salah".to_string()),
            ..langkah("Buka", HarapanLangkah::LabelMuncul("Benar".to_string()))
        }],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "gagal_verifikasi");
    assert_eq!(laporan.replan, 0);
    assert_eq!(sumber.klik, vec!["Buka"]);
}

#[test]
fn parser_kata_langkah_di_dalam_string_bukan_field() {
    assert!(
        parse_langkah_pilot(r#"{"tujuan":"klik \"langkah\" sekarang","target":"Simpan"}"#)
            .is_none()
    );
    // Kunci langkah bersarang di objek lain bukan field rencana.
    assert!(parse_langkah_pilot(
        r#"{"meta":{"langkah":1},"tujuan":"klik Simpan","target":"Simpan"}"#
    )
    .is_none());
}

// ---------------------------------------------------------------------
// Regresi koreksi audit v0.9.7 (2 tinggi, 2 sedang, 5 rendah)
// ---------------------------------------------------------------------

#[test]
fn grup_rusak_di_bawah_grup_teratas_tidak_bocor_separuh() {
    // [grup 5 langkah 1 kedaluwarsa, grup 5 langkah 2 segar,
    // grup 6 segar]: panggilan pertama mengembalikan grup 6,
    // sisa separuh grup 5 wajib ikut dibuang utuh — bukan
    // ter-undo seolah grup utuh pada panggilan kedua.
    let mut tumpukan = TumpukanTransaksi::new();
    let mut lama = checkpoint_grup(Some(5), "Buka");
    lama.at_ms = 1_000;
    tumpukan.dorong(lama, 1_000);
    let mut segar5 = checkpoint_grup(Some(5), "Tab");
    segar5.at_ms = 1_000 + TTL_TRANSAKSI_MS;
    tumpukan.dorong(segar5, 1_000 + TTL_TRANSAKSI_MS);
    let mut segar6 = checkpoint_grup(Some(6), "Simpan");
    segar6.at_ms = 1_000 + TTL_TRANSAKSI_MS;
    tumpukan.dorong(segar6, 1_000 + TTL_TRANSAKSI_MS);
    let grup6 = tumpukan
        .ambil_grup_teratas(1_001 + TTL_TRANSAKSI_MS, 0)
        .unwrap();
    assert_eq!(grup6.len(), 1);
    assert_eq!(grup6[0].grup, Some(6));
    assert!(
        tumpukan
            .ambil_grup_teratas(1_001 + TTL_TRANSAKSI_MS, 0)
            .is_err(),
        "sisa separuh grup 5 bocor"
    );
    assert!(tumpukan.is_empty());
}

#[test]
fn fase_snapshot_undo_abort_sebelum_dan_di_tengah_tidak_menyentuh() {
    let grup = vec![
        checkpoint_grup(Some(3), "Buka"),
        checkpoint_grup(Some(3), "Tab"),
    ];
    // Abort sudah aktif (datang di tengah kompensasi):
    // nol pemulihan fokus/clipboard.
    let mut disentuh = 0;
    let (hasil, dihentikan) = pulihkan_snapshot_grup(&grup, &|| true, |_| {
        disentuh += 1;
    });
    assert!(hasil.is_empty() && dihentikan && disentuh == 0);
    // Abort datang sesudah pemulihan pertama: sisanya berhenti.
    let jalan = std::cell::Cell::new(0);
    let (hasil, dihentikan) = pulihkan_snapshot_grup(&grup, &|| jalan.get() >= 1, |c| {
        jalan.set(jalan.get() + 1);
        c.label_langkah.clone()
    });
    assert_eq!(hasil.len(), 1);
    assert!(dihentikan);
    // Tanpa abort: semua pulih urutan terbalik.
    let (hasil, dihentikan) = pulihkan_snapshot_grup(&grup, &|| false, |c| c.label_langkah.clone());
    assert_eq!(hasil.len(), 2);
    assert!(!dihentikan);
    assert_eq!(hasil[0].as_deref(), Some("Tab"));
}

#[test]
fn retry_undo_kompensasi_selesai_bukan_tanpa_kebalikan() {
    let mut checkpoint = checkpoint_grup(Some(3), "Buka");
    assert!(langkah_tanpa_kebalikan(&checkpoint));
    checkpoint.kebalikan_label = Some("Tutup".to_string());
    assert!(!langkah_tanpa_kebalikan(&checkpoint));
    // Kompensasi berhasil: label dikosongkan + ditandai.
    checkpoint.kebalikan_label = None;
    checkpoint.kompensasi_selesai = true;
    assert!(!langkah_tanpa_kebalikan(&checkpoint));
}

#[test]
fn disela_di_tengah_langkah_langkah_berikutnya_tidak_jalan() {
    let mut sumber = SumberRantai::new(
        &["Buka"],
        &[("Buka", &["Tab"][..]), ("Tab", &["Simpan"][..])],
    );
    sumber.sela_saat_klik = true;
    let rencana = RencanaPilot {
        langkah: vec![
            langkah("Buka", HarapanLangkah::LabelMuncul("Tab".to_string())),
            langkah("Tab", HarapanLangkah::LabelMuncul("Simpan".to_string())),
        ],
    };
    let laporan = jalankan_rantai(&mut sumber, &rencana);
    assert!(!laporan.selesai, "{}", laporan.ringkasan());
    assert_eq!(laporan.kode_alasan, "disela");
    // Langkah pertama yang terlanjur jalan tercatat jujur,
    // langkah kedua tidak pernah diklik.
    assert_eq!(sumber.klik, vec!["Buka"]);
    assert_eq!(laporan.langkah.len(), 1);
    assert!(laporan.langkah[0].selesai);
}

#[test]
fn patch_mempertahankan_kebalikan_asli_di_dalam_amplop() {
    let rencana = RencanaPilot {
        langkah: vec![LangkahPilot {
            kebalikan_label: Some("Batal".to_string()),
            ..langkah("Simpan", HarapanLangkah::WilayahBerubah)
        }],
    };
    let amplop = rencana.amplop_label();
    assert!(amplop.contains(&"Batal".to_string()));
    let patch = vec![LangkahPilot {
        kebalikan_label: Some("Batal".to_string()),
        ..langkah("Simpan", HarapanLangkah::WilayahBerubah)
    }];
    assert!(validasi_patch_replan(&patch, &amplop).is_ok());
    // Kebalikan asing tetap ditolak.
    let patch = vec![LangkahPilot {
        kebalikan_label: Some("Hapus".to_string()),
        ..langkah("Simpan", HarapanLangkah::WilayahBerubah)
    }];
    assert!(validasi_patch_replan(&patch, &amplop).is_err());
}

#[test]
fn pemicu_kill_switch_pertama_tidak_ditimpa() {
    let slot = std::sync::Mutex::new(None);
    catat_pemicu_pertama(&slot, PemicuBatalPilot::EscDuaKali);
    catat_pemicu_pertama(&slot, PemicuBatalPilot::MouseGerak);
    assert_eq!(*slot.lock().unwrap(), Some(PemicuBatalPilot::EscDuaKali));
}

#[test]
fn posisi_kursor_diharapkan_kemas_negatif_utuh() {
    semar::desktop::catat_posisi_kursor_diharapkan(-1920, 1079);
    assert_eq!(
        semar::desktop::posisi_kursor_diharapkan(),
        Some((-1920, 1079))
    );
    semar::desktop::catat_posisi_kursor_diharapkan(i32::MIN, i32::MAX);
    assert_eq!(
        semar::desktop::posisi_kursor_diharapkan(),
        Some((i32::MIN, i32::MAX))
    );
}
