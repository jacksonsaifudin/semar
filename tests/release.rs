//! Pemeriksaan permukaan rilis: versi binary dan berkas pendamping.

use std::process::Command;

#[test]
fn version_flag_reports_cargo_version() {
    for flag in ["--version", "-V", "version"] {
        let out = Command::new(env!("CARGO_BIN_EXE_semar"))
            .arg(flag)
            .output()
            .expect("binary semar jalan");
        assert!(out.status.success(), "{flag} harus sukses");
        let text = String::from_utf8(out.stdout).expect("keluaran UTF-8");
        assert_eq!(text.trim(), format!("semar {}", env!("CARGO_PKG_VERSION")));
    }
}

#[test]
fn help_mentions_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_semar"))
        .arg("--help")
        .output()
        .expect("binary semar jalan");
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).expect("keluaran UTF-8");
    assert!(text.contains("--version"), "bantuan menyebut --version");
}

#[test]
fn changelog_names_current_version() {
    let changelog = include_str!("../CHANGELOG.md");
    assert!(
        changelog.contains(env!("CARGO_PKG_VERSION")),
        "CHANGELOG menyebut versi saat ini"
    );
}
