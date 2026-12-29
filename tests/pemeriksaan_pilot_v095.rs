//! Regresi v0.9.5: residu berhenti/domain/transaksi,
//! inferensi abortable, dan Pilot Loop mock.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use semar::catalog::DailyAction;
use semar::command::Action;
use semar::kapabilitas::domain_manifest_sah;
#[cfg(unix)]
use semar::otak::CurlTransport;
use semar::otak::{HttpRequestSpec, Transport};
use semar::pilot::{buat_crop, golden_pilot_mock, paket_som_lokal, HasilVlm, KlienVlm, KonfigVlm};
use semar::transaksi::{
    normalisasi_kebalikan_checkpoint, rencana_pulih, Checkpoint, LangkahPulih, SnapshotRingan,
    StatusPasca,
};
use semar::visual2::{Mark, Rect2, RgbaImage};

#[test]
fn domain_manifest_0x_huruf_besar_ditolak() {
    for buruk in ["0X7F000001", "0XA9FEA9FE", "0x7f.0.0.1", "0X7f.0.0.1"] {
        assert!(!domain_manifest_sah(buruk), "{buruk}");
    }
    assert!(domain_manifest_sah("contoh.com"));
}

fn checkpoint_kebalikan(from: &str, to: &str) -> Checkpoint {
    Checkpoint {
        id: 1,
        label: "rename_file".into(),
        at_ms: 0,
        epoch: 0,
        aksi: vec![Action::Daily(DailyAction::RenameFile {
            from: PathBuf::from("a.txt"),
            to: PathBuf::from("b.txt"),
            bound: None,
        })],
        sebelum: SnapshotRingan::default(),
        sesudah: SnapshotRingan::default(),
        syarat: Vec::new(),
        vonis: StatusPasca::Terverifikasi,
        kebalikan: vec![Action::Daily(DailyAction::RenameFile {
            from: PathBuf::from(from),
            to: PathBuf::from(to),
            bound: None,
        })],
        grup: None,
        kebalikan_label: None,
        kompensasi_selesai: false,
        label_langkah: None,
    }
}

#[test]
fn kebalikan_rename_campuran_absolut_relatif_tidak_bisa() {
    // Kedua arah campuran: tidak ter-resolve, jujur TidakBisa,
    // tidak pernah jadi langkah Kebalikan yang dieksekusi.
    for (from, to) in [("/sb/b.txt", "a.txt"), ("b.txt", "/sb/a.txt")] {
        let mut checkpoint = checkpoint_kebalikan(from, to);
        normalisasi_kebalikan_checkpoint(&mut checkpoint);
        // Normalisasi tidak mengarang resolusi campuran.
        let rencana = rencana_pulih(&checkpoint, &SnapshotRingan::default());
        assert!(
            matches!(rencana.as_slice(), [LangkahPulih::TidakBisa { .. }]),
            "{from} -> {to}: {rencana:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn curl_abortable_membunuh_proses_tidur_cepat() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "semar-curl-abort-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("curl-tidur");
    std::fs::write(&fake, "#!/bin/sh\ncat >/dev/null\nsleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let transport = Arc::new(CurlTransport::with_program(
        fake.to_string_lossy().into_owned(),
    ));
    let spec = HttpRequestSpec {
        max_time_detik: None,
        method: "POST",
        url: "http://127.0.0.1:11434/api/chat".to_string(),
        headers: Vec::new(),
        body: "{}".to_string(),
    };
    let abort = Arc::new(AtomicBool::new(false));
    let (t2, a2, s2) = (Arc::clone(&transport), Arc::clone(&abort), spec.clone());
    let mulai = Instant::now();
    let pekerja = std::thread::spawn(move || t2.send_abortable(&s2, &a2));
    std::thread::sleep(Duration::from_millis(150));
    abort.store(true, Ordering::SeqCst);
    let err = pekerja.join().unwrap().unwrap_err();
    assert!(
        mulai.elapsed() < Duration::from_secs(2),
        "{:?}",
        mulai.elapsed()
    );
    assert!(err.contains("dibatalkan Berhenti Darurat"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

struct TransportHitung {
    panggilan: AtomicUsize,
    badan: String,
}
impl Transport for TransportHitung {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        self.panggilan.fetch_add(1, Ordering::SeqCst);
        Ok((200, self.badan.clone()))
    }
}

#[test]
fn vlm_cloud_tidak_pernah_dipanggil_dan_mock_loopback_jalan() {
    let img = RgbaImage::filled(320, 200, [10, 10, 10, 255]).unwrap();
    let marks = vec![Mark {
        id: 1,
        rect: Rect2 {
            x: 20,
            y: 20,
            w: 80,
            h: 30,
        },
        normalized: (0, 0, 0, 0),
        label: "Simpan".into(),
        label_rect: None,
        score_milli: 900,
        sources: 1,
    }];
    let crop = buat_crop(&img, &[marks[0].rect], &marks, 10, 672).unwrap();
    let paket = paket_som_lokal(&crop).unwrap();
    let abort = AtomicBool::new(false);

    let hitung = Arc::new(TransportHitung {
        panggilan: AtomicUsize::new(0),
        badan: "{\"message\":{\"content\":\"{\\\"mark_id\\\":1,\\\"x\\\":5,\\\"y\\\":5,\\\"yakin\\\":0.9}\"}}"
            .to_string(),
    });
    let cloud = KlienVlm::new(
        KonfigVlm {
            url: "https://vlm.contoh.com:11434".into(),
            model: "apa-pun".into(),
            ..KonfigVlm::default()
        },
        hitung.clone() as Arc<dyn Transport>,
    );
    assert!(matches!(
        cloud.tanya(&paket, &crop, "klik Simpan", &abort),
        HasilVlm::Fallback(_)
    ));
    assert_eq!(hitung.panggilan.load(Ordering::SeqCst), 0);

    let lokal = KlienVlm::new(KonfigVlm::default(), hitung.clone() as Arc<dyn Transport>);
    assert!(matches!(
        lokal.tanya(&paket, &crop, "klik Simpan", &abort),
        HasilVlm::Titik(_)
    ));
    assert_eq!(hitung.panggilan.load(Ordering::SeqCst), 1);
}

#[test]
fn golden_pilot_mock_json_dan_target() {
    let laporan = golden_pilot_mock();
    assert!(laporan.latensi.p95_total() < 2000.0);
    let json = laporan.json();
    assert!(json.contains("\"mock\":true"), "{json}");
    assert!(json.contains("\"capture_diff\""), "{json}");
    assert!(json.contains("\"vlm\""), "{json}");
}

struct TransportLambat;
impl Transport for TransportLambat {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        std::thread::sleep(Duration::from_secs(30));
        Ok((200, "{}".to_string()))
    }
}

struct TransportTangkap {
    badan: std::sync::Mutex<String>,
}
impl Transport for TransportTangkap {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        *self.badan.lock().unwrap() = spec.body.clone();
        Ok((
            200,
            "{\"message\":{\"content\":\"{\\\"mark_id\\\":1,\\\"x\\\":15,\\\"y\\\":15,\\\"yakin\\\":0.9}\"}}"
                .to_string(),
        ))
    }
}

fn crop_simpan() -> (semar::pilot::CropPilot, semar::pilar::PaketSom) {
    let img = RgbaImage::filled(320, 200, [10, 10, 10, 255]).unwrap();
    let marks = vec![Mark {
        id: 1,
        rect: Rect2 {
            x: 20,
            y: 20,
            w: 80,
            h: 30,
        },
        normalized: (0, 0, 0, 0),
        label: "Simpan".into(),
        label_rect: None,
        score_milli: 900,
        sources: 1,
    }];
    let crop = buat_crop(&img, &[marks[0].rect], &marks, 10, 672).unwrap();
    let paket = paket_som_lokal(&crop).unwrap();
    (crop, paket)
}

#[test]
fn vlm_dibatalkan_terbedakan_dan_watchdog_pendek() {
    let (crop, paket) = crop_simpan();
    let klien = KlienVlm::new(
        KonfigVlm::default(),
        Arc::new(TransportLambat) as Arc<dyn Transport>,
    )
    .dengan_timeout(Duration::from_millis(300));
    // Abort di tengah panggilan = Dibatalkan, bukan Fallback.
    let abort = Arc::new(AtomicBool::new(false));
    let (k2, c2, p2, a2) = (
        KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportLambat) as Arc<dyn Transport>,
        )
        .dengan_timeout(Duration::from_secs(30)),
        crop.clone(),
        paket.clone(),
        Arc::clone(&abort),
    );
    let mulai = Instant::now();
    let pekerja = std::thread::spawn(move || k2.tanya(&p2, &c2, "klik Simpan", &a2));
    std::thread::sleep(Duration::from_millis(100));
    abort.store(true, Ordering::SeqCst);
    assert_eq!(pekerja.join().unwrap(), HasilVlm::Dibatalkan);
    assert!(mulai.elapsed() < Duration::from_secs(2));
    // Tanpa abort, watchdog pendek memutus Ollama lambat.
    let mulai = Instant::now();
    let hasil = klien.tanya(&paket, &crop, "klik Simpan", &AtomicBool::new(false));
    assert!(matches!(hasil, HasilVlm::Fallback(_)), "{hasil:?}");
    assert!(
        mulai.elapsed() < Duration::from_secs(2),
        "{:?}",
        mulai.elapsed()
    );
}

#[test]
fn vlm_tujuan_diredaksi_sebelum_prompt() {
    let (crop, paket) = crop_simpan();
    let tangkap = Arc::new(TransportTangkap {
        badan: std::sync::Mutex::new(String::new()),
    });
    let klien = KlienVlm::new(KonfigVlm::default(), tangkap.clone() as Arc<dyn Transport>);
    let hasil = klien.tanya(
        &paket,
        &crop,
        "klik Simpan password: rahasia123",
        &AtomicBool::new(false),
    );
    assert!(matches!(hasil, HasilVlm::Titik(_)), "{hasil:?}");
    assert!(!tangkap.badan.lock().unwrap().contains("rahasia123"));
}

struct TransportGagalCepat;
impl Transport for TransportGagalCepat {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        Err("jaringan putus".to_string())
    }
}

#[test]
fn jeda_retry_abort_tidak_tertahan_sleep() {
    let config = semar::otak::OtakConfig::new(semar::otak::Provider::Lokal, None, "")
        .unwrap_or_else(|_| {
            semar::otak::OtakConfig::new(semar::otak::Provider::OpenAi, None, "kunci-uji").unwrap()
        });
    let transport: Arc<dyn Transport> = Arc::new(TransportGagalCepat);
    let abort = Arc::new(AtomicBool::new(false));
    let (t2, a2) = (Arc::clone(&transport), Arc::clone(&abort));
    let mulai = Instant::now();
    let pekerja = std::thread::spawn(move || {
        semar::otak::call_ai_deadline_abortable(
            &config,
            &t2,
            "sistem",
            "halo",
            10,
            Duration::from_secs(30),
            Duration::from_secs(5),
            Instant::now() + Duration::from_secs(60),
            Some(&a2),
        )
    });
    std::thread::sleep(Duration::from_millis(200));
    abort.store(true, Ordering::SeqCst);
    let err = pekerja.join().unwrap().unwrap_err();
    assert!(
        mulai.elapsed() < Duration::from_secs(2),
        "{:?}",
        mulai.elapsed()
    );
    assert!(err.contains("dibatalkan Berhenti Darurat"), "{err}");
}
