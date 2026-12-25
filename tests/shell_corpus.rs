//! Corpus shell: obfuskasi kutip/caret/backtick, flag encoded
//! PowerShell yang disingkat, penghapusan massal varian flag,
//! pemisah menempel, nama pendek 8.3, jalur UNC berawalan
//! `\\?\`, dan symlink bernama polos di direktori kerja tetap
//! BLOCK. Perintah coding wajar berkutip tetap sah berizin
//! perintah persis.

#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::path::PathBuf;

use semar::command::{shell_block_reason, windows_operational_reason};
#[cfg(unix)]
use semar::engine::{Engine, Launcher};
#[cfg(unix)]
use semar::sandbox::Sandbox;

fn wajib_block(command: &str) {
    assert!(
        shell_block_reason(command, None).is_some(),
        "wajib BLOCK: {command}"
    );
}

fn wajib_sah(command: &str) {
    assert!(
        shell_block_reason(command, None).is_none(),
        "wajib sah berizin: {command} ({:?})",
        shell_block_reason(command, None)
    );
}

#[test]
fn obfuskasi_kutip_backtick_caret_tetap_block() {
    for command in [
        r"type C:\Win`dows\System32\jahat.txt",
        "S`et-Service Spooler -StartupType Disabled",
        "r`m -rf data",
        r"type C:\Win^dows\System32\jahat.txt",
        "s^c config jahat binPath= C:\\jahat.exe",
        "S'et'-Service Spooler",
        "r''m -rf data",
        "\"r\"m -rf data",
        "echo pass`word",
        "s^u^d^o id",
    ] {
        wajib_block(command);
    }
}

#[test]
fn perintah_sah_berkutip_tetap_sah() {
    for command in [
        "echo \"halo dunia\"",
        "git commit -m \"perbaiki tombol simpan\"",
        "echo 'catatan harian'",
        "git commit -m \"fix: don't break the build\"",
        "echo a^b",
        "grep -e pola berkas.txt",
        "cargo test -- --nocapture",
    ] {
        wajib_sah(command);
    }
}

#[test]
fn flag_encoded_powershell_singkatan_tetap_block() {
    for command in [
        "powershell -e ZGVs",
        "powershell -ec ZGVs",
        "powershell -en ZGVs",
        "powershell -enc ZGVs",
        "powershell -enco ZGVs",
        "powershell -encoded ZGVs",
        "powershell -EncodedCommand ZGVs",
        "powershell -encodedcommand:ZGVs",
        "powershell -e:ZGVs",
        "pwsh -E ZGVs",
        "powershell.exe -ec ZGVs",
        "pwsh.exe -en ZGVs",
        "cmd /c powershell -e ZGVs",
        "powershell -NoProfile -e ZGVs",
        "powershell -ExecutionPolicy Bypass -e ZGVs",
        "powershell -WindowStyle Hidden -ec ZGVs",
    ] {
        wajib_block(command);
    }
}

#[test]
fn flag_powershell_sah_tetap_sah() {
    for command in [
        "powershell -ExecutionPolicy Bypass -Command Get-Date",
        "powershell -ep Bypass -c Get-Date",
        "powershell -ex Bypass -Command Get-Date",
        "powershell -exec Bypass -Command Get-Date",
        "pwsh -NoProfile -Command Get-Date",
        "powershell -WindowStyle Hidden -Command Get-Date",
        "powershell -Command Get-ChildItem",
        "grep -e pola berkas.txt",
        "cargo build -e",
    ] {
        wajib_sah(command);
    }
}

#[test]
fn hapus_massal_varian_flag_tetap_block() {
    for command in [
        "rm -rv data",
        "rm -vr data",
        "rm -rvf data",
        "rm -ir data",
        "rm -dr data",
        "rm -vrf data",
        "rm -R data",
        "rm -Rf data",
        "rm --recursive data",
        "rd/s/q data",
        "del/s/q *.tmp",
        "rd/s data",
        "erase/s/q *.tmp",
        "find . -execdir rm {} +",
        "find . -exec /bin/rm {} +",
        "find . -exec /usr/bin/rm {} +",
        "find . -execdir /bin/rm {} +",
    ] {
        wajib_block(command);
    }
}

#[test]
fn hapus_satu_berkas_dan_flag_r_lain_tetap_sah() {
    for command in [
        "rm -v catatan.txt",
        "rm catatan.txt",
        "grep -r pola src",
        "ls -R src",
        "find . -exec echo {} +",
        "del catatan.txt",
        "rd folder-kosong",
    ] {
        wajib_sah(command);
    }
}

#[test]
fn pemisah_menempel_dan_nama_pendek_tetap_block() {
    for command in [
        r"dir c:\windows;dir",
        r"dir c:\windows|findstr x",
        r"type \\host\c$\windows;dir",
        r"dir c:\window~1",
        r"type c:\window~1\system~1\jahat.txt",
        r"type \window~1\jahat.txt",
        r"type c:window~1\jahat.txt",
        r"type \\host\c$\window~1\jahat.txt",
        r"type system~1\jahat.txt",
        r"type syswow~1\jahat.txt",
        r"dir c:\windows,dir",
        r"echo x>c:\windows\jahat.txt",
    ] {
        wajib_block(command);
    }
    // Folder pengguna bernama mirip tetap sah.
    wajib_sah(r"type window~1\catatan.txt");
    wajib_sah(r"type C:\Users\Bos\window~1\catatan.txt");
}

#[test]
fn unc_awalan_panjang_dan_editor_registry_tetap_block() {
    for path in [
        r"\\?\UNC\host\c$\windows\jahat.txt",
        r"\\?\UNC\host\admin$\jahat.txt",
        r"\\?\C:\Windows\System32\jahat.txt",
        r"\\?\UNC\host\c$\window~1\jahat.txt",
    ] {
        assert!(
            windows_operational_reason(path).is_some(),
            "wajib BLOCK: {path}"
        );
    }
    for command in [
        "regedit",
        "regedit.exe /s jahat.reg",
        "regini jahat.ini",
        r"C:\Windows\regedit.exe",
        "start regedit",
    ] {
        wajib_block(command);
    }
    wajib_sah("echo regedit-catatan");
    wajib_sah("type catatan-regedit.txt");
}

#[cfg(unix)]
struct NoopLauncher;
#[cfg(unix)]
impl Launcher for NoopLauncher {
    fn launch_app(&self, _: &std::path::Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(unix)]
fn temp_engine(name: &str) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-shell-corpus-{name}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::new(sandbox, BTreeMap::new(), Box::new(NoopLauncher)).unwrap();
    (engine, dir)
}

#[cfg(unix)]
#[test]
fn symlink_nama_polos_dan_operator_tetap_block() {
    let (engine, dir) = temp_engine("symlink-polos");
    let system = dir.join("windows").join("system32");
    std::fs::create_dir_all(&system).unwrap();
    let link = dir.join("winlink");
    std::os::unix::fs::symlink(&system, &link).unwrap();
    for command in [
        "terminal echo winlink".to_string(),
        "terminal echo halo >winlink".to_string(),
        format!("terminal echo -Path={}", link.display()),
        "terminal echo (winlink)".to_string(),
        "terminal echo x;echo winlink".to_string(),
    ] {
        let out = engine.handle_command(&command);
        match out.pending {
            Some(pending) => {
                let err = engine
                    .approve(&pending.hash)
                    .expect_err("symlink ke wilayah sistem wajib ditolak");
                assert!(
                    err.contains("symlink") || err.contains("BLOCK"),
                    "{command}: {err}"
                );
            }
            None => assert_eq!(out.classification, "BLOCK", "{command}: {}", out.message),
        }
    }
    // Nama polos yang bukan symlink wilayah sistem tetap sah.
    std::fs::write(dir.join("catatan.txt"), "halo").unwrap();
    let out = engine.handle_command("terminal echo catatan.txt");
    let pending = out.pending.expect("izin shell sah");
    assert!(engine.approve(&pending.hash).is_ok());
    let out = engine.handle_command("terminal echo nama-tidak-ada");
    let pending = out.pending.expect("izin shell sah");
    assert!(engine.approve(&pending.hash).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}
