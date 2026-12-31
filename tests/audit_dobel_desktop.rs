//! Regresi temuan auditor wilayah desktop: pencocokan
//! jendela anti-spoof judul, volume backend palsu, geometri
//! anti-overflow, bounds melampaui i32, identitas elemen
//! kosong, jumlah klik/gulir, ikatan target klik, kompensasi
//! SendInput parsial, dan pilih_output/crop primer. Semua
//! logika murni, berjalan di Linux.

use semar::desktop::{
    cek_token_berhenti_darurat, click_with_cursor_restore, down_terkirim_tanpa_up,
    jalankan_volume, mouse_path, parse_volume_macos, parse_xrandr_primer, pick_window_match,
    proses_cocok_persis, sasaran_volume_persen, token_berhenti_darurat, validasi_gulir,
    validasi_jumlah_klik, validasi_persen_volume, volume_tercapai, window_match_score,
    BackendVolume, IkatanTargetKlik, KeadaanVolume, VolumeAction, WindowCandidate,
};
use semar::desktop_state::{
    re_resolve_element, Bounds, ElementIdentity, ElementIntent, ElementRole, ElementSnapshot,
    ResolveError,
};
use semar::dxgi::{crop_ke_area, info_tangkapan, pilih_output};
use semar::pilot_runtime::TangkapanPilot;
use semar::visual2::RgbaImage;

fn kandidat(title: &str, process_image: &str) -> WindowCandidate {
    WindowCandidate {
        title: title.to_string(),
        process_image: process_image.to_string(),
    }
}

// ---- 5. Judul spoof tidak ikut tertutup ----

#[test]
fn spoof_judul_kalah_tier_proses_dan_tidak_ikut_tutup_semua() {
    let windows = vec![
        kandidat("Satu - Chrome", r"C:\Chrome\chrome.exe"),
        // Aplikasi lain berjudul persis "chrome": spoof.
        kandidat("chrome", r"C:\Windows\System32\cmd.exe"),
        kandidat("Dua - Chrome", r"C:\Chrome\chrome.exe"),
        // Proses bernama mirip: substring, bukan persis.
        kandidat("Helper", r"C:\Chrome\helper-chrome.exe"),
        // Nama proses sama persis, citra folder lain.
        kandidat("Tiga", r"D:\Portable\chrome.exe"),
    ];
    // Tier proses persis (90) di atas judul persis (70) dan
    // substring proses (80): substring tidak mengklaim persis.
    assert_eq!(window_match_score("chrome", &windows[0]), Some(90));
    assert_eq!(window_match_score("chrome", &windows[1]), Some(70));
    assert_eq!(window_match_score("chrome", &windows[3]), Some(80));
    assert!(proses_cocok_persis("chrome", &windows[0]));
    assert!(!proses_cocok_persis("chrome", &windows[1]));
    assert!(!proses_cocok_persis("chrome", &windows[3]));
    // Fokus memilih proses asli, bukan spoof judul.
    assert_eq!(pick_window_match("chrome", &windows), Some(0));
    // Tutup-semua hanya citra sama persis kelompok teratas:
    // spoof (1), helper (3), citra folder lain (4) tidak ikut.
    assert_eq!(
        semar::desktop::close_window_matches("chrome", &windows),
        vec![0, 2]
    );
    // Tanpa proses persis, hanya satu terbaik.
    let hanya_judul = vec![
        kandidat("Laporan keuangan", r"C:\Office\WINWORD.EXE"),
        kandidat("Laporan tahunan", r"C:\Office\WINWORD.EXE"),
    ];
    assert_eq!(
        semar::desktop::close_window_matches("laporan", &hanya_judul),
        vec![0]
    );
}

// ---- 6. Volume backend palsu ----

struct BackendPalsu {
    keadaan: KeadaanVolume,
    punya_bisu_terpisah: bool,
    abaikan_tulis: bool,
    gagal_baca_awal: bool,
    sudah_baca: bool,
}

impl BackendPalsu {
    fn baru(kiri: u16, kanan: u16, bisu_terpisah: Option<bool>) -> Self {
        Self {
            keadaan: KeadaanVolume {
                kiri,
                kanan,
                bisu_terpisah,
            },
            punya_bisu_terpisah: bisu_terpisah.is_some(),
            abaikan_tulis: false,
            gagal_baca_awal: false,
            sudah_baca: false,
        }
    }
}

impl BackendVolume for BackendPalsu {
    fn baca_volume(&mut self) -> Result<KeadaanVolume, String> {
        if self.gagal_baca_awal && !self.sudah_baca {
            self.sudah_baca = true;
            return Err("tidak terbaca".to_string());
        }
        Ok(self.keadaan)
    }
    fn tulis_volume(&mut self, kiri: u16, kanan: u16) -> Result<(), String> {
        if !self.abaikan_tulis {
            self.keadaan.kiri = kiri;
            self.keadaan.kanan = kanan;
        }
        Ok(())
    }
    fn atur_bisu_terpisah(&mut self, bisu: bool) -> Result<bool, String> {
        if self.punya_bisu_terpisah {
            if !self.abaikan_tulis {
                self.keadaan.bisu_terpisah = Some(bisu);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[test]
fn volume_verifikasi_sasaran_bukan_sekadar_arah() {
    // Tulis yang diabaikan backend: persen tidak mencapai
    // sasaran +-toleransi, wajib galat (dulu lolos karena
    // hanya dicek arah >=).
    let mut backend = BackendPalsu::baru(32768, 32768, None);
    backend.abaikan_tulis = true;
    let mut simpan = None;
    assert!(jalankan_volume(&mut backend, VolumeAction::Up, &mut simpan).is_err());
    assert!(jalankan_volume(&mut backend, VolumeAction::Down, &mut simpan).is_err());

    // Normal: naik 50 -> 55, turun -> 50, keseimbangan utuh.
    let mut backend = BackendPalsu::baru(32768, 16384, None);
    let akhir = jalankan_volume(&mut backend, VolumeAction::Up, &mut simpan).unwrap();
    assert!(volume_tercapai(akhir.persen(), 55), "{}", akhir.persen());
    assert!(akhir.kiri > akhir.kanan * 3 / 2, "rasio kanal rusak");
    let akhir = jalankan_volume(&mut backend, VolumeAction::Down, &mut simpan).unwrap();
    assert!(volume_tercapai(akhir.persen(), 50), "{}", akhir.persen());
    assert_eq!(sasaran_volume_persen(98, VolumeAction::Up), 100);
    assert_eq!(sasaran_volume_persen(3, VolumeAction::Down), 0);
}

#[test]
fn volume_bisu_simpan_level_keseimbangan_dan_turun_tidak_melepas_bisu() {
    // Tanpa bisu terpisah: bisu menyimpan level+keseimbangan
    // sebelum nol, nyala memulihkan persis.
    let mut backend = BackendPalsu::baru(40000, 20000, None);
    let mut simpan = None;
    let akhir = jalankan_volume(&mut backend, VolumeAction::Mute, &mut simpan).unwrap();
    assert!(akhir.bisu() && akhir.kiri == 0 && akhir.kanan == 0);
    assert_eq!(simpan, Some((40000, 20000)));
    // Bisu lagi saat sudah nol tidak menimpa simpanan.
    let _ = jalankan_volume(&mut backend, VolumeAction::Mute, &mut simpan).unwrap();
    assert_eq!(simpan, Some((40000, 20000)));
    let akhir = jalankan_volume(&mut backend, VolumeAction::Unmute, &mut simpan).unwrap();
    assert_eq!((akhir.kiri, akhir.kanan), (40000, 20000));

    // Dengan bisu terpisah: turun saat bisu tetap bisu.
    let mut backend = BackendPalsu::baru(32768, 32768, Some(true));
    let akhir = jalankan_volume(&mut backend, VolumeAction::Down, &mut simpan).unwrap();
    assert_eq!(akhir.bisu_terpisah, Some(true), "turun melepas bisu");
    assert!(volume_tercapai(akhir.persen(), 45));
    // Naik melepas bisu.
    let akhir = jalankan_volume(&mut backend, VolumeAction::Up, &mut simpan).unwrap();
    assert_eq!(akhir.bisu_terpisah, Some(false));
}

#[test]
fn volume_sebelum_tak_terbaca_dan_persen_di_atas_100_ditolak() {
    let mut backend = BackendPalsu::baru(32768, 32768, None);
    backend.gagal_baca_awal = true;
    let mut simpan = None;
    let galat = jalankan_volume(&mut backend, VolumeAction::Up, &mut simpan).unwrap_err();
    assert!(galat.contains("tidak terbaca"), "{galat}");
    // Aksi tidak dijalankan: level tidak berubah.
    assert_eq!(backend.keadaan.kiri, 32768);

    assert_eq!(validasi_persen_volume(0), Ok(0));
    assert_eq!(validasi_persen_volume(100), Ok(100));
    assert!(validasi_persen_volume(101).is_err());
    assert!(validasi_persen_volume(255).is_err());

    // Urai volume macOS untuk baca-balik backend itu.
    assert_eq!(
        parse_volume_macos(
            "output volume:50, input volume:75, alert volume:100, output muted:false"
        ),
        Some((50, false))
    );
    assert_eq!(
        parse_volume_macos("output volume:0, output muted:true"),
        Some((0, true))
    );
    assert_eq!(parse_volume_macos("output volume:150, output muted:false"), None);
    assert_eq!(parse_volume_macos("sampah"), None);
}

// ---- 9. Geometri anti-panic + bounds i32 ----

#[test]
fn mouse_path_koordinat_ekstrem_tidak_overflow() {
    // Selisih i32 penuh: dx*dx i64 dulu overflow.
    let path = mouse_path((i32::MIN, i32::MIN), (i32::MAX, i32::MAX));
    assert_eq!(path.last(), Some(&(i32::MAX, i32::MAX)));
    assert!(path.len() <= 41);
    let path = mouse_path((i32::MAX, 0), (i32::MIN, 0));
    assert_eq!(path.last(), Some(&(i32::MIN, 0)));
}

#[test]
fn bounds_melampaui_i32_ditolak() {
    assert!(Bounds::new(0, 0, 1920, 1080).is_some());
    assert!(Bounds::new(-1920, 0, 1920, 1080).is_some());
    assert!(Bounds::new(i32::MAX - 10, 0, 40, 20).is_none());
    assert!(Bounds::new(0, i32::MAX - 10, 40, 20).is_none());
    assert!(Bounds::new(i32::MAX - 40, 0, 40, 20).is_some());
}

// ---- 10. Identitas kosong tidak cocok pengganti ----

fn elemen(element_id: &str, bounds: Option<Bounds>) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "s1".to_string(),
        element_id: element_id.to_string(),
        app: "chrome".to_string(),
        window_id: "hwnd:1".to_string(),
        role: ElementRole::Button,
        name: "Kirim".to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds,
        actions: vec!["invoke".to_string()],
        value: None,
    }
}

#[test]
fn identitas_kosong_tidak_mengenai_pengganti() {
    let kosong = elemen("", None).identity();
    assert!(!kosong.siap_untuk_aksi());
    // Snapshot pengganti berfield kosong sama persis pun
    // tidak cocok.
    assert!(!kosong.matches(&elemen("", None)));
    assert_eq!(
        re_resolve_element(&[elemen("", None)], &kosong, ElementIntent::Activate),
        Err(ResolveError::IdentitasTidakStabil)
    );
    // Id stabil saja cukup; bounds saja cukup.
    let ber_id = elemen("aid:kirim", None).identity();
    assert!(ber_id.siap_untuk_aksi());
    assert!(ber_id.matches(&elemen("aid:kirim", None)));
    assert!(!ber_id.matches(&elemen("aid:lain", None)));
    let bounds = Bounds::new(10, 20, 100, 30);
    let ber_bounds = elemen("", bounds).identity();
    assert!(ber_bounds.siap_untuk_aksi());
    assert!(ber_bounds.matches(&elemen("", bounds)));
    assert!(!ber_bounds.matches(&elemen("", Bounds::new(11, 20, 100, 30))));
    let _ = ElementIdentity {
        snapshot_id: String::new(),
        element_id: String::new(),
        app: String::new(),
        window_id: String::new(),
        role: ElementRole::Button,
        name: String::new(),
        bounds: None,
    };
}

// ---- 11. count=0 / raksasa / scroll 0 ----

#[test]
fn jumlah_klik_dan_gulir_divalidasi() {
    assert!(validasi_jumlah_klik(0).is_err());
    assert_eq!(validasi_jumlah_klik(1), Ok(1));
    assert_eq!(validasi_jumlah_klik(3), Ok(3));
    assert!(validasi_jumlah_klik(10_000).is_err());
    assert!(validasi_gulir(0).is_err());
    assert_eq!(validasi_gulir(-3), Ok(-3));
    assert!(validasi_gulir(100_000).is_err());
    assert!(validasi_gulir(i32::MIN).is_err());
}

#[test]
fn klik_count_nol_tidak_menggerakkan_kursor() {
    let mut bergerak = false;
    let mut klik = 0usize;
    let hasil = click_with_cursor_restore(
        Some((10, 10)),
        0,
        || Ok((0, 0)),
        |_, _| {
            bergerak = true;
            Ok(())
        },
        |_, _| Ok(()),
        || Ok(()),
        || {
            klik += 1;
            Ok(())
        },
    );
    assert!(hasil.is_err());
    assert!(!bergerak, "kursor bergerak untuk count=0");
    assert_eq!(klik, 0);
}

// ---- 2. Ikatan target klik ----

#[test]
fn ikatan_target_klik_wajib_cocok_persis() {
    let ikatan = IkatanTargetKlik {
        window_id: Some("hwnd:1234".to_string()),
        process_id: Some(42),
        process_image: Some(r"C:\Chrome\chrome.exe".to_string()),
        app: Some("Chrome_WidgetWin_1".to_string()),
    };
    let sama = IkatanTargetKlik {
        window_id: Some("hwnd:1234".to_string()),
        process_id: Some(42),
        process_image: Some("c:/chrome/CHROME.EXE".to_string()),
        app: Some("chrome_widgetwin_1".to_string()),
    };
    assert!(ikatan.cocok(&sama));
    // Jendela lain di bawah penunjuk: tidak cocok.
    let lain = IkatanTargetKlik {
        window_id: Some("hwnd:9999".to_string()),
        ..sama.clone()
    };
    assert!(!ikatan.cocok(&lain));
    // Field terikat yang tidak terbaca: tidak cocok.
    let tak_terbaca = IkatanTargetKlik {
        process_image: None,
        ..sama.clone()
    };
    assert!(!ikatan.cocok(&tak_terbaca));
    // Id X11 heksa vs desimal jendela yang sama.
    let ikatan_x11 = IkatanTargetKlik {
        window_id: Some("0x2a00007".to_string()),
        ..Default::default()
    };
    let teramati_x11 = IkatanTargetKlik {
        window_id: Some("44040199".to_string()),
        ..Default::default()
    };
    assert!(ikatan_x11.cocok(&teramati_x11));
    assert!(IkatanTargetKlik::default().kosong());
}

// ---- 8. Kompensasi SendInput parsial ----

#[test]
fn down_terkirim_tanpa_up_dikompensasi_terbalik() {
    // down,down,up terkirim 2 dari 3: down kedua belum
    // berpasangan... urutan: [1,1,-1] terkirim 2 -> [1].
    assert_eq!(down_terkirim_tanpa_up(&[1, 1, -1], 2), vec![1, 0]);
    // Pasangan lengkap terkirim: tidak ada kompensasi.
    assert!(down_terkirim_tanpa_up(&[1, -1], 2).is_empty());
    // Roda (0) tidak memasangkan down.
    assert_eq!(down_terkirim_tanpa_up(&[1, 0, -1], 2), vec![0]);
    // Tidak ada yang terkirim: tidak ada kompensasi.
    assert!(down_terkirim_tanpa_up(&[1, -1], 0).is_empty());
    // Klik mouse down saja terkirim.
    assert_eq!(down_terkirim_tanpa_up(&[1, -1], 1), vec![0]);
}

// ---- 1. Token generasi darurat ----

#[test]
fn token_darurat_sekarang_sah() {
    // Token yang baru ditangkap tanpa abort di antaranya
    // sah. (Abort sungguhan tidak ditekan di tes ini agar
    // tidak mengganggu tes lain yang berbagi proses.)
    let token = token_berhenti_darurat();
    assert!(cek_token_berhenti_darurat(token).is_ok());
    assert!(cek_token_berhenti_darurat(token.wrapping_add(1)).is_err());
}

// ---- 4. pilih_output + crop primer ----

#[test]
fn pilih_output_tanpa_primer_tidak_memilih_diam_diam() {
    // Primer identitas kedua: dipilih.
    assert_eq!(
        pilih_output(&[(-1920, 0, 0, 1080, 1), (0, 0, 1920, 1080, 1)]),
        Some(1)
    );
    // Primer rotasi non-identitas + monitor lain identitas:
    // TIDAK memilih monitor lain diam-diam.
    assert_eq!(
        pilih_output(&[(0, 0, 1920, 1080, 2), (-1920, 0, 0, 1080, 1)]),
        None
    );
    // Tanpa primer sama sekali.
    assert_eq!(pilih_output(&[(-1920, 0, 0, 1080, 1)]), None);
    assert_eq!(pilih_output(&[]), None);
}

#[test]
fn crop_gdi_virtual_ke_primer_dan_label_sumber() {
    // Layar virtual 4x2 origin (-2,0): kolom kiri monitor
    // lain, kolom kanan primer 2x2 di (0,0).
    let mut pixels = Vec::new();
    for _ in 0..2 {
        for x in 0..4u8 {
            pixels.extend_from_slice(&[x, 0, 0, 255]);
        }
    }
    let mut gambar = RgbaImage::new(4, 2, pixels).unwrap();
    gambar.origin_x = -2;
    gambar.origin_y = 0;
    let tangkapan = TangkapanPilot {
        gambar: gambar.clone(),
        dirty_native: None,
        sumber: "gdi".to_string(),
        capture_ms: 1.0,
    };
    let info = info_tangkapan(&tangkapan);
    assert_eq!(info.sumber, "gdi");
    assert_eq!((info.origin_x, info.lebar), (-2, 4));
    assert!(!info.primer, "GDI virtual mengaku primer");

    let primer = crop_ke_area(&gambar, 0, 0, 2, 2).unwrap();
    assert_eq!((primer.width, primer.height), (2, 2));
    assert_eq!((primer.origin_x, primer.origin_y), (0, 0));
    // Piksel primer adalah kolom x=2,3 gambar asal.
    assert_eq!(primer.pixels[0], 2);
    assert_eq!(primer.pixels[4], 3);
    // Area yang tidak muat: galat, bukan crop sebagian.
    assert!(crop_ke_area(&gambar, 0, 0, 3, 2).is_err());
    assert!(crop_ke_area(&gambar, -4, 0, 2, 2).is_err());
}

#[test]
fn parse_xrandr_primer_terbaca() {
    let raw = "Screen 0: minimum 320 x 200, current 3840 x 1080\n\
               DP-1 connected 1920x1080-1920+0 (normal) 527mm x 296mm\n\
               HDMI-1 connected primary 1920x1080+0+0 (normal) 527mm x 296mm\n";
    assert_eq!(parse_xrandr_primer(raw), Some((0, 0, 1920, 1080)));
    assert_eq!(parse_xrandr_primer("DP-1 connected 1920x1080+0+0"), None);
}
