//! Regresi logika murni tangan Windows (SEMAR v0.9.2 kelompok A):
//! pencocokan jendela EnumWindows, interpolasi gerakan kursor,
//! pengkodean clipboard CF_UNICODETEXT, penafsiran baterai
//! SYSTEM_POWER_STATUS, dan kode tombol media/volume. Semua
//! berjalan di Linux; FFI Windows-nya sendiri hanya terkompilasi
//! untuk target Windows.

#[cfg(not(windows))]
use semar::desktop::Desktop;
use semar::desktop::{
    battery_info_from_power_status, clipboard_text_from_utf16, clipboard_utf16_units,
    close_window_matches, cursor_arrived, media_vk, mouse_path, pick_window_match, volume_vk,
    MediaAction, SystemDesktop, VolumeAction, WindowCandidate, MAX_CLIPBOARD_UNITS,
};

fn candidate(title: &str, process_image: &str) -> WindowCandidate {
    WindowCandidate {
        title: title.to_string(),
        process_image: process_image.to_string(),
    }
}

#[test]
fn fokus_cocok_nama_proses_tanpa_exe_dan_huruf_besar() {
    let windows = vec![
        candidate(
            "Dokumen - Word",
            r"C:\Program Files\Microsoft Office\WINWORD.EXE",
        ),
        candidate(
            "YouTube - Google Chrome",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ),
    ];
    assert_eq!(pick_window_match("chrome", &windows), Some(1));
    assert_eq!(pick_window_match("Chrome.EXE", &windows), Some(1));
    assert_eq!(pick_window_match("winword", &windows), Some(0));
}

#[test]
fn fokus_proses_persis_mengalahkan_judul_persis_spoof() {
    let windows = vec![
        candidate(
            "Catatan rapat - Notepad",
            r"C:\Windows\System32\notepad.exe",
        ),
        candidate("notepad", r"C:\Windows\System32\cmd.exe"),
    ];
    // Substring judul cocok. Proses persis (notepad.exe asli)
    // mengalahkan judul persis "notepad" milik cmd.exe: judul
    // bisa dipalsukan aplikasi lain, citra proses tidak.
    assert_eq!(pick_window_match("rapat", &windows), Some(0));
    assert_eq!(pick_window_match("notepad", &windows), Some(0));
    assert_eq!(pick_window_match("tidak-ada", &windows), None);
    assert_eq!(pick_window_match("", &windows), None);
    assert_eq!(pick_window_match("   ", &windows), None);
}

#[test]
fn fokus_seri_dimenangkan_urutan_enumerasi_pertama() {
    let windows = vec![
        candidate("Satu - Chrome", r"C:\Chrome\chrome.exe"),
        candidate("Dua - Chrome", r"C:\Chrome\chrome.exe"),
    ];
    assert_eq!(pick_window_match("chrome", &windows), Some(0));
}

#[test]
fn tutup_proses_persis_menutup_semua_jendela_aplikasi() {
    let windows = vec![
        candidate("Satu - Chrome", r"C:\Chrome\chrome.exe"),
        candidate("Dokumen - Word", r"C:\Office\WINWORD.EXE"),
        candidate("Dua - Chrome", r"C:\Chrome\chrome.exe"),
    ];
    assert_eq!(close_window_matches("chrome", &windows), vec![0, 2]);
}

#[test]
fn tutup_substring_lemah_hanya_satu_jendela_terbaik() {
    let windows = vec![
        candidate("Laporan keuangan 2026", r"C:\Office\WINWORD.EXE"),
        candidate("Laporan tahunan", r"C:\Office\WINWORD.EXE"),
    ];
    assert_eq!(close_window_matches("laporan", &windows), vec![0]);
    assert!(close_window_matches("tidak-ada", &windows).is_empty());
    assert!(close_window_matches("", &windows).is_empty());
}

#[test]
fn jalur_mouse_tiba_persis_dan_terbatas() {
    let path = mouse_path((0, 0), (1920, 1080));
    assert_eq!(path.last(), Some(&(1920, 1080)));
    assert!(path.len() > 1 && path.len() <= 41);
    // Monoton menuju tujuan di kedua sumbu, tanpa lompat balik.
    for pair in path.windows(2) {
        assert!(pair[1].0 >= pair[0].0 && pair[1].1 >= pair[0].1);
    }
    // Arah negatif (monitor lain) juga tiba persis.
    let path = mouse_path((500, 500), (-800, -200));
    assert_eq!(path.last(), Some(&(-800, -200)));
    for pair in path.windows(2) {
        assert!(pair[1].0 <= pair[0].0 && pair[1].1 <= pair[0].1);
    }
}

#[test]
fn jalur_mouse_dekat_atau_diam_satu_langkah() {
    assert_eq!(mouse_path((10, 10), (10, 10)), vec![(10, 10)]);
    assert_eq!(mouse_path((10, 10), (15, 12)), vec![(15, 12)]);
}

#[test]
fn verifikasi_kursor_tiba_dengan_toleransi_kecil() {
    assert!(cursor_arrived((100, 200), (100, 200)));
    assert!(cursor_arrived((102, 198), (100, 200)));
    assert!(!cursor_arrived((103, 200), (100, 200)));
    assert!(!cursor_arrived((100, 210), (100, 200)));
}

#[test]
fn clipboard_utf16_pulang_pergi_termasuk_emoji() {
    let units = clipboard_utf16_units("halo bos 🙂").unwrap();
    assert_eq!(units.last(), Some(&0));
    assert_eq!(clipboard_text_from_utf16(&units).unwrap(), "halo bos 🙂");
    // Sisa sesudah NUL pertama diabaikan.
    let mut padded = units.clone();
    padded.extend_from_slice(&[0x41, 0x42]);
    assert_eq!(clipboard_text_from_utf16(&padded).unwrap(), "halo bos 🙂");
    assert_eq!(clipboard_text_from_utf16(&[]).unwrap(), "");
}

#[test]
fn clipboard_menolak_nul_surrogate_dan_kelebihan_ukuran() {
    assert!(clipboard_utf16_units("a\0b").is_err());
    assert!(clipboard_text_from_utf16(&[0xD83D, 0]).is_err());
    let huge = "a".repeat(MAX_CLIPBOARD_UNITS + 1);
    assert!(clipboard_utf16_units(&huge).is_err());
    let huge_units = vec![0x61u16; MAX_CLIPBOARD_UNITS + 1];
    assert!(clipboard_text_from_utf16(&huge_units).is_err());
}

#[test]
fn baterai_dari_power_status_mentah() {
    let charging = battery_info_from_power_status(1, 8, 73).unwrap();
    assert_eq!(charging.percent, 73);
    assert!(charging.status.contains("mengisi daya"));
    let full = battery_info_from_power_status(1, 1, 100).unwrap();
    assert!(full.status.contains("penuh"));
    let on_battery = battery_info_from_power_status(0, 2, 18).unwrap();
    assert!(on_battery.status.contains("memakai baterai"));
    assert!(on_battery.status.contains("lemah"));
    let critical = battery_info_from_power_status(0, 4, 5).unwrap();
    assert!(critical.status.contains("kritis"));
    // Tanpa baterai / persen tak diketahui: galat jujur.
    assert!(battery_info_from_power_status(1, 128, 255).is_err());
    assert!(battery_info_from_power_status(0, 1, 255).is_err());
}

#[test]
fn kode_tombol_media_dan_volume_windows() {
    assert_eq!(media_vk(MediaAction::PlayPause), 0xB3);
    assert_eq!(media_vk(MediaAction::Play), 0xB3);
    assert_eq!(media_vk(MediaAction::Pause), 0xB3);
    assert_eq!(media_vk(MediaAction::Next), 0xB0);
    assert_eq!(media_vk(MediaAction::Previous), 0xB1);
    assert_eq!(volume_vk(VolumeAction::Up), Some(0xAF));
    assert_eq!(volume_vk(VolumeAction::Down), Some(0xAE));
    assert_eq!(volume_vk(VolumeAction::MuteToggle), Some(0xAD));
    assert_eq!(volume_vk(VolumeAction::Mute), None);
    assert_eq!(volume_vk(VolumeAction::Unmute), None);
}

#[test]
fn read_clipboard_bawaan_gagal_jujur_di_backend_tanpa_jalur() {
    // Di Linux/macOS SystemDesktop belum punya jalur baca:
    // wajib Err jelas, bukan isi karangan. (Di Windows jalur
    // CF_UNICODETEXT nyata yang menjawab.)
    #[cfg(not(windows))]
    assert!(SystemDesktop.read_clipboard().is_err());
    #[cfg(windows)]
    let _ = SystemDesktop;
}
