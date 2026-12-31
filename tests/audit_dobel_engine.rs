//! Regresi audit dobel wilayah engine: langkah rencana tidak
//! dibajak handler modul, proses anak tidak mewarisi env
//! rahasia, alias handler modul kena Berhenti Darurat,
//! Mode Privasi membekukan kendali CDP/antrian, dan label
//! rahasia berjarak jauh tetap menutup nilai di ucapan.
//! Semua lokal: desktop palsu, tanpa Chrome sungguhan
//! (sambungan CDP yang lolos gerbang gagal jujur karena
//! browser memang tidak tersambung).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, VolumeStatus, WindowSnapshot};
use semar::engine::{
    ikatan_dari_elemen, module_route_for, ringkasan_ucapan_aman, Engine, Launcher, MODULE_ROUTES,
};
#[cfg(unix)]
use semar::engine::SystemLauncher;
use semar::sandbox::Sandbox;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit-dobel-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone, Default)]
struct DesktopPalsu {
    diketik: Arc<Mutex<Vec<String>>>,
}

impl Desktop for DesktopPalsu {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.diketik.lock().unwrap().push(text.to_string());
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(vec![WindowSnapshot {
            id: "1".into(),
            app: "editor".into(),
            title: "editor".into(),
            focused: true,
            bounds: None,
        }])
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Ok(VolumeStatus {
            percent: 50,
            muted: false,
        })
    }
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap()
}

fn engine_desktop(dir: &Path, desktop: DesktopPalsu) -> Engine {
    Engine::with_desktop(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
        Box::new(desktop),
    )
    .unwrap()
}

// ----------------------------------------------------------------
// 1. Langkah rencana tervalidasi tidak dibajak handler modul
// ----------------------------------------------------------------

#[test]
fn rencana_ketik_dom_jalan_sebagai_type_text_bukan_cdp() {
    let dir = temp_dir("rencana-ketik-dom");
    let desktop = DesktopPalsu::default();
    let engine = engine_desktop(&dir, desktop.clone());

    // "ketik dom 3 halo" tervalidasi rencana sebagai
    // type_text "dom 3 halo": yang dieksekusi wajib itu,
    // bukan ketik CDP ke elemen DOM 3.
    let report = engine
        .run_plan_observed("uji-ketik-dom", &["ketik dom 3 halo".to_string()])
        .unwrap();
    // type_text tidak punya invariant lokal terbaca, jadi
    // loop boleh berhenti "tidak terverifikasi" sesudah
    // mengeksekusinya; yang wajib adalah aksi tervalidasi
    // itu yang jalan, bukan CDP.
    assert_eq!(report.steps.len(), 1, "{}", report.display());
    assert!(
        report.display().contains("type_text"),
        "{}",
        report.display()
    );
    assert_eq!(
        desktop.diketik.lock().unwrap().as_slice(),
        ["dom 3 halo"],
        "langkah rencana wajib mengetik teks tervalidasi"
    );
    assert!(
        !report.display().contains("browser belum tersambung"),
        "{}",
        report.display()
    );

    // Perintah Bos langsung yang sama tetap frasa modul CDP:
    // gagal jujur browser belum tersambung, tidak mengetik.
    let hasil = engine.handle_command("ketik dom 3 halo");
    assert_eq!(hasil.classification, "GAGAL", "{}", hasil.message);
    assert!(
        hasil.message.contains("browser belum tersambung"),
        "{}",
        hasil.message
    );
    assert_eq!(desktop.diketik.lock().unwrap().len(), 1);

    // Langkah rencana frasa modul murni pun tidak menyentuh
    // CDP: ia berhenti sebagai langkah tak tervalidasi,
    // bukan dieksekusi handler modul.
    let report = engine.run_plan_observed("uji-klik-dom", &["klik dom 3".to_string()]);
    if let Ok(report) = report {
        assert!(
            !report.display().contains("browser belum tersambung"),
            "{}",
            report.display()
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// 2. Proses anak tidak mewarisi env rahasia; shell tetap jalan
// ----------------------------------------------------------------

#[test]
fn env_rahasia_tidak_bocor_ke_shell_dan_peluncur() {
    let dir = temp_dir("env-anak");
    let engine = engine_in(&dir);
    let rahasia = [
        ("SEMAR_TOKEN", "token-semar-uji-9f3a"),
        ("SEMAR_PANEL_KEY", "kunci-panel-uji-9f3a"),
        ("CONTOH_TOKEN", "token-contoh-uji-9f3a"),
        ("CONTOH_API_KEY", "apikey-contoh-uji-9f3a"),
        ("CONTOH_SECRET", "secret-contoh-uji-9f3a"),
        ("CONTOH_BIASA", "biasa-contoh-uji-9f3a"),
    ];
    let lama: Vec<(&str, Option<std::ffi::OsString>)> = rahasia
        .iter()
        .map(|(nama, _)| (*nama, std::env::var_os(nama)))
        .collect();
    for (nama, nilai) in &rahasia {
        std::env::set_var(nama, nilai);
    }

    // Shell eksplisit Bos tetap jalan dan PATH tetap ada,
    // tetapi tidak satu pun nilai/nama rahasia induk bocor.
    #[cfg(unix)]
    let perintah_env = "terminal printenv";
    #[cfg(windows)]
    let perintah_env = "terminal set";
    #[cfg(not(any(unix, windows)))]
    let perintah_env = "terminal printenv";
    let hasil = engine.handle_command(perintah_env);
    for (nama, nilai) in &rahasia {
        assert!(
            !hasil.message.contains(nilai),
            "{nama} bocor ke shell: {}",
            hasil.message
        );
        assert!(
            !hasil.message.contains(nama),
            "nama {nama} bocor ke shell: {}",
            hasil.message
        );
    }
    assert!(
        hasil.message.contains("PATH="),
        "PATH wajib tetap diwariskan: {}",
        hasil.message
    );
    let hasil = engine.handle_command("terminal echo halo-anak-jalan");
    assert!(
        hasil.message.contains("halo-anak-jalan"),
        "shell eksplisit wajib tetap jalan: {}",
        hasil.message
    );

    // Peluncur sistem (launch_app) anaknya sama bersihnya.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let skrip = dir.join("tulis-env.sh");
        std::fs::write(&skrip, "#!/bin/sh\nenv > \"$1\"\necho jalan >> \"$1\"\n").unwrap();
        std::fs::set_permissions(&skrip, std::fs::Permissions::from_mode(0o755)).unwrap();
        let keluaran = dir.join("env-anak.txt");
        SystemLauncher
            .launch_app(&skrip, &[keluaran.to_string_lossy().into_owned()])
            .unwrap();
        let mut isi = String::new();
        for _ in 0..100 {
            if let Ok(teks) = std::fs::read_to_string(&keluaran) {
                if teks.contains("jalan") {
                    isi = teks;
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(isi.contains("jalan"), "anak peluncur tidak jalan: {isi:?}");
        assert!(isi.contains("PATH="), "PATH anak hilang: {isi}");
        for (nama, nilai) in &rahasia {
            assert!(!isi.contains(nilai), "{nama} bocor ke peluncur: {isi}");
            assert!(!isi.contains(nama), "nama {nama} bocor ke peluncur: {isi}");
        }
    }

    for (nama, nilai) in lama {
        match nilai {
            Some(nilai) => std::env::set_var(nama, nilai),
            None => std::env::remove_var(nama),
        }
    }
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// 3. Alias handler modul kena Berhenti Darurat + audit
// ----------------------------------------------------------------

/// Semua frasa yang ditangani handler modul, termasuk alias
/// yang dulu tidak terdaftar di MODULE_ROUTES.
const FRASA_HANDLER: &[&str] = &[
    "cari web kucing",
    "rincian layar",
    "bacakan layar",
    "baca layar",
    "lihat layar",
    "isi layar",
    "apa yang ada di layar",
    "apa isi layar saya",
    "tolong baca layar",
    "tolong baca layar saya",
    "sambung browser otomatis",
    "buka browser mode kendali",
    "baca teks layar",
    "ocr layar",
    "read screen text",
    "cari teks layar simpan",
    "tandai layar",
    "tanda layar",
    "alat mcp",
    "daftar alat mcp",
    "mcp tools",
    "snapshot mcp",
    "mcp snapshot",
    "sambung browser ws://127.0.0.1:9222/devtools/page/abc",
    "dom browser",
    "elemen browser",
    "browser dom",
    "klik dom 3",
    "ketik dom 3 halo",
    "navigasi browser http://127.0.0.1:8765/",
    "teks halaman browser",
    "baca halaman browser",
    "transkrip offline tidak-ada.wav",
    "ingat fakta saya kota semarang",
    "fakta saya kota",
    "cari fakta semarang",
    "riwayat fakta saya kota",
    "lupakan fakta saya kota",
    "profil fakta",
    "benchmark semar 8",
    "konsolidasi memori",
    "konsolidasikan memori",
    "cari memori kucing",
    "graf kebiasaan",
    "daftar konsolidasi",
    "daftar tab chrome",
    "tab chrome apa saja",
    "buka tab chrome http://127.0.0.1:8765/",
    "pindah tab chrome 2",
    "tutup tab chrome 2",
    "tunggu halaman chrome",
    "cek halaman chrome",
    "youtube chrome play",
    "youtube chrome pause",
    "youtube chrome fullscreen",
    "cari youtube chrome kucing",
    "putar youtube chrome kucing",
    "baca gmail chrome",
    "gmail chrome baca",
    "kirim gmail chrome a@b.id | halo | isi",
    "daftar ekstensi chrome",
    "aktifkan ekstensi chrome AdBlock",
    "nonaktifkan ekstensi chrome AdBlock",
    "hasil ekstensi chrome",
];

#[test]
fn alias_handler_modul_terdaftar_dan_kena_berhenti_darurat() {
    // Satu sumber kebenaran: tiap frasa handler (termasuk
    // alias) terdaftar untuk audit/klasifikasi, dan tiap
    // kepala MODULE_ROUTES kanonik ada di tabel handler.
    for frasa in FRASA_HANDLER {
        assert!(
            module_route_for(frasa).is_some(),
            "{frasa} tidak terdaftar di tabel handler modul"
        );
    }
    for (frasa, _modul) in MODULE_ROUTES {
        let kepala = frasa
            .split(" <")
            .next()
            .unwrap_or(frasa)
            .split(" [")
            .next()
            .unwrap_or(frasa);
        assert!(
            module_route_for(kepala).is_some(),
            "kepala MODULE_ROUTES {kepala} tidak ada di tabel handler"
        );
    }
    // Alias CDP/ekstensi berisiko (audit fail-closed sama
    // seperti frasa kanoniknya); baca lokal murni tidak.
    for frasa in [
        "elemen browser",
        "browser dom",
        "baca halaman browser",
        "tab chrome apa saja",
        "daftar ekstensi chrome",
        "hasil ekstensi chrome",
    ] {
        assert!(
            module_route_for(frasa).unwrap().2,
            "{frasa} wajib berisiko"
        );
    }
    for frasa in ["baca layar", "ocr layar", "daftar alat mcp", "mcp snapshot"] {
        assert!(
            !module_route_for(frasa).unwrap().2,
            "{frasa} baca lokal, bukan berisiko"
        );
    }

    let dir = temp_dir("berhenti-alias");
    let engine = engine_desktop(&dir, DesktopPalsu::default());
    engine.emergency_stop();
    for frasa in FRASA_HANDLER {
        let hasil = engine.handle_command(frasa);
        assert_eq!(hasil.classification, "GAGAL", "{frasa}: {}", hasil.message);
        assert!(
            hasil.message.contains("berhenti darurat"),
            "{frasa} melewati Berhenti Darurat: {}",
            hasil.message
        );
    }
    // Tidak ada yang terantri selama berhenti.
    engine.reset();
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// 4. Mode Privasi membekukan kendali CDP/antrian
// ----------------------------------------------------------------

#[test]
fn privasi_membekukan_kendali_cdp_sambung_dan_antri() {
    let dir = temp_dir("privasi-cdp");
    let engine = engine_desktop(&dir, DesktopPalsu::default());
    engine.set_privacy(true).unwrap();

    // Kendali/sambung/antri/egress dibekukan, termasuk
    // sambung ke ws loopback (endpoint CDP selalu loopback,
    // yang dibekukan adalah kendalinya).
    for frasa in [
        "klik dom 3",
        "ketik dom 3 halo",
        "tutup tab chrome 2",
        "pindah tab chrome 2",
        "sambung browser ws://127.0.0.1:9222/devtools/page/abc",
        "sambung browser otomatis",
        "buka browser mode kendali",
        "daftar ekstensi chrome",
        "aktifkan ekstensi chrome AdBlock",
        "nonaktifkan ekstensi chrome AdBlock",
        "youtube chrome play",
        "youtube chrome pause",
        "youtube chrome fullscreen",
        "cari youtube chrome kucing",
        "putar youtube chrome kucing",
        "baca gmail chrome",
        "gmail chrome baca",
        "kirim gmail chrome a@b.id | halo | isi",
        "cari web kucing",
        "buka tab chrome https://contoh.id/",
        "navigasi browser https://contoh.id/",
        "buka tab chrome http://127.0.0.1.evil.example/",
        "navigasi browser http://127.0.0.1@jahat.example/",
    ] {
        let hasil = engine.handle_command(frasa);
        assert_eq!(hasil.classification, "GAGAL", "{frasa}: {}", hasil.message);
        assert!(
            hasil.message.contains("Mode Privasi"),
            "{frasa} tidak dibekukan privasi: {}",
            hasil.message
        );
    }

    // Baca lokal murni tetap jalan (atau gagal teknis jujur
    // tanpa galat privasi): daftar lokal, memori lokal,
    // baca DOM/halaman/tab lewat sesi yang sudah ada.
    for frasa in [
        "alat mcp",
        "daftar alat mcp",
        "mcp tools",
        "hasil ekstensi chrome",
        "graf kebiasaan",
        "daftar konsolidasi",
        "konsolidasi memori",
        "konsolidasikan memori",
        "cari memori kucing",
        "profil fakta",
        "fakta saya kota",
        "benchmark semar 8",
        "dom browser",
        "elemen browser",
        "browser dom",
        "teks halaman browser",
        "baca halaman browser",
        "daftar tab chrome",
        "tab chrome apa saja",
        "tunggu halaman chrome",
        "cek halaman chrome",
        "rincian layar",
        "baca layar",
        "ocr layar",
        "snapshot mcp",
        "mcp snapshot",
        "transkrip offline tidak-ada.wav",
    ] {
        let hasil = engine.handle_command(frasa);
        assert!(
            !hasil.message.contains("Mode Privasi"),
            "{frasa} baca lokal wajib tetap jalan saat privasi: {}",
            hasil.message
        );
    }

    // Pengecualian loopback persis: navigasi/buka tab ke
    // loopback tidak kena gerbang privasi (gagalnya teknis
    // CDP karena browser tidak tersambung, bukan privasi).
    for frasa in [
        "navigasi browser http://127.0.0.1:8765/",
        "navigasi browser http://localhost:8765/",
        "buka tab chrome http://127.0.0.1:8765/",
    ] {
        let hasil = engine.handle_command(frasa);
        assert!(
            !hasil.message.contains("Mode Privasi"),
            "{frasa} loopback persis wajib lolos gerbang privasi: {}",
            hasil.message
        );
    }

    // Antrian ekstensi: yang terantri sebelum privasi tidak
    // diserahkan selama privasi, antrian baru ditolak, dan
    // sesudah privasi mati antrian lama utuh (ditahan, bukan
    // dibuang) sedangkan yang ditolak tidak pernah masuk.
    engine.set_privacy(false).unwrap();
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    assert!(engine.antri_ext_chrome("{\"aksi\":\"daftar_ekstensi\"}".into()));
    engine.set_privacy(true).unwrap();
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    assert!(!engine.antri_ext_chrome("{\"aksi\":\"atur_ekstensi\"}".into()));
    engine.set_privacy(false).unwrap();
    assert_eq!(
        engine.ambil_perintah_ext_chrome().as_deref(),
        Some("{\"aksi\":\"daftar_ekstensi\"}")
    );
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// 5. Label rahasia berjarak jauh menutup nilai di ucapan
// ----------------------------------------------------------------

#[test]
fn ucapan_label_rahasia_berjarak_jauh_tetap_tertutup() {
    // Nilai berbentuk aman (berstrip/rumus/kutip/angka
    // berkelompok) sesudah label rahasia di klausa yang sama
    // tidak dilindungi, sejauh apa pun jarak labelnya.
    for (pesan, terlarang) in [
        ("Kata sandi saya adalah rata-rata", "rata-rata"),
        ("Kata sandi saya adalah H2O", "H2O"),
        ("token saya yang baru adalah langkah-langkah", "langkah-langkah"),
        ("password saya adalah 'senang'", "senang"),
        ("kode verifikasi saya adalah 3.600 detik", "3.600"),
        ("api key saya adalah H2O dan CO2", "H2O"),
        ("api key saya adalah H2O dan CO2", "CO2"),
        ("Kata sandi saya, adalah rata-rata", "rata-rata"),
        ("Kata sandi: rata-rata", "rata-rata"),
        ("secret saya adalah bagaimana?", "bagaimana"),
        ("Kata sandi kunci jawaban adalah H2O", "H2O"),
    ] {
        let caption = ringkasan_ucapan_aman("SEPELE", pesan);
        assert!(
            !caption.contains(terlarang),
            "{pesan:?} -> {caption:?} (tidak boleh mengandung {terlarang:?})"
        );
    }

    // Tanpa label, sesudah batas klausa, dan kunci jawaban:
    // token aman tetap tampil.
    for (pesan, wajib) in [
        ("Rata-rata dari 3 angka itu adalah 9, Bos.", "Rata-rata"),
        ("Rumus kimia air adalah H2O, Bos.", "H2O"),
        ("kunci jawaban H2O untuk soal waktu 5 detik", "H2O"),
        ("kunci jawaban soal ini adalah H2O", "H2O"),
        ("Kata sandi sudah diganti. Rumus air adalah H2O", "H2O"),
        ("Password sudah diganti; rata-rata nilai naik", "rata-rata"),
        ("token lama dicabut! Langkah 1/1 selesai", "1/1"),
        ("1 jam = 3.600 detik, Bos.", "3.600 detik"),
    ] {
        let caption = ringkasan_ucapan_aman("SEPELE", pesan);
        assert!(
            caption.contains(wajib),
            "{pesan:?} -> {caption:?} (harap mengandung {wajib:?})"
        );
    }
}

// ----------------------------------------------------------------
// 6. Klik picker dari resolusi elemen terikat jendelanya
// ----------------------------------------------------------------

#[test]
fn ikatan_klik_dari_elemen_hanya_id_jendela() {
    let elemen = |window_id: &str| ElementSnapshot {
        snapshot_id: "s".to_string(),
        element_id: "e".to_string(),
        app: "chrome".to_string(),
        window_id: window_id.to_string(),
        role: ElementRole::Button,
        name: "Your Chrome".to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(10, 10, 100, 40),
        actions: vec!["click".to_string()],
        value: None,
    };
    // Id jendela elemen terikat persis; nama aplikasi tidak
    // diikat (bentuknya beda dari kelas jendela teramati).
    let ikatan = ikatan_dari_elemen(&elemen("hwnd:1234"));
    assert_eq!(ikatan.window_id.as_deref(), Some("hwnd:1234"));
    assert!(ikatan.app.is_none() && ikatan.process_id.is_none());
    assert!(ikatan.process_image.is_none());
    // Id kosong/spasi: ikatan kosong, klik koordinat biasa.
    assert!(ikatan_dari_elemen(&elemen("")).kosong());
    assert!(ikatan_dari_elemen(&elemen("   ")).kosong());
}
