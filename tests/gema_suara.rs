//! Regresi gema suara sendiri: ucapan SEMAR yang tertangkap
//! mikrofon tidak boleh masuk lagi sebagai perintah.

use semar::interrupt::{InterruptController, InterruptDecision};

fn bicara() -> InterruptController {
    let mut c = InterruptController::new();
    c.start_speaking("Chrome belum jalan, Bos. Buka Chrome dulu ya.");
    c
}

#[test]
fn gema_persis_dibuang() {
    let mut c = bicara();
    assert_eq!(
        c.on_user_speech("belum jalan bos", 0.95, 1_000),
        InterruptDecision::IgnoreEcho
    );
    assert!(c.is_speaking());
}

#[test]
fn gema_potongan_dibuang() {
    let mut c = bicara();
    assert_eq!(
        c.on_user_speech("belum jalan", 0.95, 1_000),
        InterruptDecision::IgnoreEcho
    );
    // Potongan berawalan kata perintah juga gema, bukan selaan.
    assert_eq!(
        c.on_user_speech("buka chrome", 0.95, 1_100),
        InterruptDecision::IgnoreEcho
    );
    assert!(c.is_speaking());
}

#[test]
fn gema_salah_dengar_dekat_dibuang() {
    let mut c = bicara();
    assert_eq!(
        c.on_user_speech("belum jalan boss", 0.9, 1_000),
        InterruptDecision::IgnoreEcho
    );
    assert_eq!(
        c.on_user_speech("belum jalam bos", 0.9, 1_100),
        InterruptDecision::IgnoreEcho
    );
    assert!(c.is_speaking());
}

#[test]
fn gema_ekor_sesudah_selesai_bicara_dibuang() {
    let mut c = bicara();
    c.finish_speaking_at(2_000);
    // Transkrip STT terlambat tiba dalam jendela pengaman.
    assert_eq!(
        c.on_user_speech("belum jalan bos", 0.95, 3_500),
        InterruptDecision::IgnoreEcho
    );
    assert_eq!(
        c.on_user_speech("belum jalan pos", 0.9, 4_000),
        InterruptDecision::IgnoreEcho
    );
}

#[test]
fn perintah_berbeda_tetap_jalan() {
    let mut c = bicara();
    match c.on_user_speech("tutup firefox sekarang", 0.95, 1_000) {
        InterruptDecision::RealInterruption { heard, .. } => {
            assert_eq!(heard, "tutup firefox sekarang");
        }
        other => panic!("perintah berbeda harus selaan sungguhan: {other:?}"),
    }
    // Sesudah selesai bicara + jeda lewat, perintah normal lolos.
    let mut c = bicara();
    c.finish_speaking_at(2_000);
    assert_eq!(
        c.on_user_speech("buka chrome", 0.95, 20_000),
        InterruptDecision::NotSpeaking
    );
}

#[test]
fn berhenti_saat_bicara_tetap_bekerja() {
    for kata in ["berhenti", "batalkan", "stop bicara"] {
        let mut c = bicara();
        match c.on_user_speech(kata, 0.9, 1_000) {
            InterruptDecision::RealInterruption { .. } => {}
            other => panic!("{kata} harus menyela: {other:?}"),
        }
        assert!(!c.is_speaking());
    }
}
