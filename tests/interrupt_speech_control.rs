//! Corpus keputusan selaan untuk frasa kendali bicara, negasi
//! berhenti, perintah mesin, dan darurat. Lapisan HUD menahan
//! penerusan kendali bicara ke mesin; modul ini memutuskan
//! ucapan SEMAR berhenti atau lanjut.

#![allow(dead_code)]

#[path = "../src/interrupt.rs"]
mod interrupt;

use interrupt::*;

const SPEAKING: &str = "saya membacakan laporan yang panjang untuk Bos";

fn decide(heard: &str, confidence: f32) -> (InterruptDecision, InterruptController) {
    let mut ctl = InterruptController::new();
    ctl.start_speaking(SPEAKING);
    let decision = ctl.on_user_speech(heard, confidence, 1_000);
    (decision, ctl)
}

#[test]
fn negasi_murni_ucapan_lanjut_bukan_selaan() {
    for heard in [
        "jangan berhenti dulu",
        "jangan berhenti",
        "jangan stop dulu",
        "jangan diam",
        "jangan berhenti bicara",
        "tolong jangan berhenti dulu",
        "semar jangan berhenti",
        "don't stop",
        "do not stop",
        "do not stop talking",
        "never stop",
        "terus bicara",
        "lanjutkan bicara",
        "lanjut bicara",
        "keep talking",
        "keep speaking",
    ] {
        let (decision, ctl) = decide(heard, 0.95);
        match decision {
            InterruptDecision::FalseInterruption { resume_text } => {
                assert_eq!(resume_text, SPEAKING, "{heard}");
            }
            other => panic!("{heard}: harus selaan palsu, dapat {other:?}"),
        }
        assert!(ctl.is_speaking(), "{heard}: ucapan harus lanjut");
        assert_eq!(ctl.speaking_text(), SPEAKING, "{heard}");
    }
}

#[test]
fn kendali_bicara_murni_selaan_sungguhan() {
    for heard in [
        "stop bicara",
        "berhenti bicara",
        "setop bicara",
        "diam",
        "diam dulu",
        "diam sebentar",
        "tolong diam",
        "semar diam",
        "berhenti ngomong",
        "jangan bicara dulu",
        "jangan ngomong",
        "stop talking",
        "stop speaking",
        "be quiet",
        "quiet please",
        "shut up",
        "cukup",
        "sudah cukup",
        "tunggu dulu",
        "sebentar dulu",
        "hold on",
        "hang on",
        "diam dong",
        "stop bicara sekarang",
        "stop bicara lalu",
        "berhenti bicara sebentar",
        "please stop talking now",
    ] {
        let (decision, ctl) = decide(heard, 0.95);
        assert!(
            matches!(decision, InterruptDecision::RealInterruption { .. }),
            "{heard}: harus selaan sungguhan, dapat {decision:?}"
        );
        assert!(!ctl.is_speaking(), "{heard}: ucapan harus berhenti");
    }
}

#[test]
fn kendali_bicara_keyakinan_rendah_tetap_sungguhan() {
    // Frasa kendali eksplisit tidak ditahan verifikasi hanya
    // karena keyakinan pengenal suara rendah.
    for heard in ["diam dulu", "stop bicara", "be quiet"] {
        let (decision, _) = decide(heard, 0.2);
        assert!(
            matches!(decision, InterruptDecision::RealInterruption { .. }),
            "{heard}: {decision:?}"
        );
    }
}

#[test]
fn perintah_mesin_dan_darurat_tetap_selaan_sungguhan() {
    // Diteruskan ke mesin oleh lapisan HUD (bukan kendali
    // bicara): keputusan di sini tetap menghentikan ucapan dan
    // teksnya utuh.
    for heard in [
        "stop musik",
        "berhenti putar musik",
        "stop the music",
        "berhenti putar video",
        "stop timer",
        "berhenti darurat",
        "berhenti",
        "stop",
        "buka notepad lalu ketik halo",
    ] {
        let (decision, ctl) = decide(heard, 0.9);
        match decision {
            InterruptDecision::RealInterruption { heard: kept, .. } => {
                assert_eq!(kept, heard, "{heard}");
            }
            other => panic!("{heard}: harus selaan sungguhan, dapat {other:?}"),
        }
        assert!(!ctl.is_speaking(), "{heard}");
    }
}

#[test]
fn majemuk_kendali_dan_negasi_dengan_perintah() {
    // Majemuk kendali: selaan sungguhan walau keyakinan rendah
    // dan sisa perintah pendek.
    for heard in [
        "stop bicara lalu buka chrome",
        "diam lalu buka chrome",
        "diam dan buka chrome",
    ] {
        let (decision, _) = decide(heard, 0.3);
        assert!(
            matches!(decision, InterruptDecision::RealInterruption { .. }),
            "{heard}: {decision:?}"
        );
    }
    // Majemuk negasi + perintah bukan frasa murni: perintahnya
    // selaan sungguhan di lapisan server (HUD menangani sisa
    // perintahnya tanpa menghentikan ucapan).
    let (decision, _) = decide("jangan berhenti dulu buka chrome", 0.9);
    assert!(
        matches!(decision, InterruptDecision::RealInterruption { .. }),
        "{decision:?}"
    );
}

#[test]
fn bukan_frasa_murni_tidak_ditelan_klasifikasi() {
    // Cerita yang menyebut kata berhenti bukan negasi murni dan
    // bukan kendali murni; aturan umum yang menilai.
    let (decision, _) = decide("dia bilang jangan berhenti kemarin", 0.9);
    assert!(
        matches!(decision, InterruptDecision::RealInterruption { .. }),
        "{decision:?}"
    );
    // Backchannel dan gema tidak berubah.
    let (decision, ctl) = decide("iya iya", 0.9);
    assert!(
        matches!(decision, InterruptDecision::FalseInterruption { .. }),
        "{decision:?}"
    );
    assert!(ctl.is_speaking());
    let (decision, ctl) = decide("membacakan laporan yang panjang", 0.9);
    assert_eq!(decision, InterruptDecision::IgnoreEcho);
    assert!(ctl.is_speaking());
    // Ambigu 1-2 kata tetap ditahan verifikasi.
    let (decision, _) = decide("eh anu", 0.6);
    assert!(
        matches!(decision, InterruptDecision::HoldVerify { .. }),
        "{decision:?}"
    );
}

#[test]
fn negasi_tidak_mengubah_generasi_ucapan() {
    let mut ctl = InterruptController::new();
    let gen = ctl.start_speaking(SPEAKING);
    ctl.advance_spoken(3);
    let decision = ctl.on_user_speech("jangan berhenti dulu", 0.95, 1_000);
    match decision {
        InterruptDecision::FalseInterruption { resume_text } => {
            assert_eq!(resume_text, "yang panjang untuk Bos");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ctl.generation_id(), gen);
    assert!(ctl.is_speaking());
}
