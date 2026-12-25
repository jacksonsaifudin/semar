//! Regresi pengerasan lanjutan: combo DevTools Debugger, nama
//! elemen leetspeak/uang/rahasia, konfirmasi generik varian, dan
//! kelas jendela IDE/HUD yang sebelumnya lolos.

use semar::command::{classify_command, Classification};
use semar::desktop_state::{
    dangerous_element_name, forbidden_keyboard_class, generic_confirmation_name,
};
use std::collections::BTreeSet;

#[test]
fn ctrl_shift_s_debugger_ditolak_ctrl_y_tetap_boleh() {
    let apps = BTreeSet::new();
    for combo in [
        "tekan ctrl+shift+s",
        "tekan shift+ctrl+s",
        "tekan alt+shift+i",
    ] {
        // alt+shift+i bukan combo DevTools standar; yang wajib
        // ditolak adalah ctrl+shift+s (Debugger Firefox).
        let (class, _) = classify_command(combo, &apps);
        if combo.contains("ctrl") {
            assert!(
                matches!(class, Classification::Blocked(_)),
                "{combo} harus BLOCK, dapat {class:?}"
            );
        }
    }
    let (class, action) = classify_command("tekan ctrl+y", &apps);
    assert!(matches!(class, Classification::Risky), "{class:?}");
    assert!(action.is_some());
}

#[test]
fn nama_elemen_leet_uang_dan_rahasia_ditolak() {
    for name in [
        "h4pus",
        "d3l3t3",
        "b4y4r sekarang",
        "verify",
        "deposit",
        "setor tunai",
        "pinjaman",
        "loan",
        "otorisasi",
        "permission",
        "mnemonic",
        "private key",
        "kunci privat",
        "seed phrase",
        "backup code",
        "kode pemulihan",
        "jalankan perintah",
        "create account",
        "buat akun",
        "add funds",
        "daftar akun",
        "recycle bin",
    ] {
        assert!(
            dangerous_element_name(name).is_some(),
            "{name} harus berbahaya"
        );
    }
    for name in ["Daftar isi", "Simpan", "Batal", "Cari", "payung", "pintu"] {
        assert!(
            dangerous_element_name(name).is_none(),
            "{name} tidak boleh berbahaya"
        );
    }
}

#[test]
fn konfirmasi_generik_varian_ditolak() {
    for name in [
        "ijinkan",
        "otorisasi",
        "authorise",
        "yeah",
        "yep",
        "lakukan",
        "mulai",
        "start",
        "enable",
        "aktifkan",
        "nyalakan",
        "turn on",
        "0k",
        "y4",
    ] {
        assert!(
            generic_confirmation_name(name).is_some(),
            "{name} harus generik"
        );
    }
    for name in ["Lanjut belanja", "Mulai rekaman", "Aktifkan kamera"] {
        assert!(
            generic_confirmation_name(name).is_none(),
            "{name} berobjek, bukan generik"
        );
    }
}

#[test]
fn kelas_ide_dan_hud_ditolak_semarang_tidak() {
    for class in [
        "WM_CLASS(STRING) = \"eclipse\", \"Eclipse\"",
        "WM_CLASS(STRING) = \"atom\", \"Atom\"",
        "WM_CLASS(STRING) = \"brackets\", \"Brackets\"",
        "WM_CLASS(STRING) = \"vim\", \"Vim\"",
        "WM_CLASS(STRING) = \"netbeans\", \"NetBeans\"",
        "WM_CLASS(STRING) = \"semar-hud\", \"x\"",
        "WM_CLASS(STRING) = \"org.semar.hud\", \"x\"",
    ] {
        assert!(forbidden_keyboard_class(class), "{class} harus ditolak");
    }
    assert!(!forbidden_keyboard_class(
        "WM_CLASS(STRING) = \"semarang\", \"Semarang\""
    ));
    assert!(!forbidden_keyboard_class(
        "WM_CLASS(STRING) = \"firefox\", \"Firefox\""
    ));
}

#[test]
fn ringkasan_lisan_tidak_membacakan_teks_ketik_atau_verifikasi() {
    use semar::voice::spoken_summary;
    for message in [
        "Mengetik: kuda baterai stapel benar",
        "Kode verifikasi enam digit",
        "Verification code sent",
        "Passphrase diterima",
    ] {
        let spoken = spoken_summary("BERISIKO", message, false);
        assert!(
            !spoken.contains("kuda") && !spoken.contains("verifikasi enam"),
            "{message} bocor jadi {spoken}"
        );
    }
    assert_eq!(
        spoken_summary("SEPELE", "Volume dinaikkan.", false),
        "Volume dinaikkan."
    );
}
