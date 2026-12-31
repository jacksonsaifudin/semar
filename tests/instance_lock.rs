//! Satu sandbox hanya boleh dilayani satu instans SEMAR: instans
//! kedua harus ditolak dengan alasan yang jelas, bukan jalan
//! berdampingan dengan persetujuan dan berhenti-darurat terpisah.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn serve(dir: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["serve", "--sandbox"])
        .arg(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary semar jalan")
}

/// Baca stdout sampai baris pembuka persis instans pertama
/// ("SEMAR berjalan...") dengan batas waktu, supaya tes
/// tidak menggantung selamanya bila instans pertama gagal
/// mulai dan instans kedua tidak lahir sebelum kunci
/// instans pertama benar-benar dipegang (baris lain yang
/// lebih dulu tercetak tidak dihitung siap).
fn read_line_timeout(child: &mut Child, timeout: Duration) -> Option<String> {
    let stdout = child.stdout.take().expect("stdout instans");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = BufReader::new(stdout);
        loop {
            let mut line = String::new();
            match lines.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(String::new());
                    return;
                }
                Ok(_) if line.starts_with("SEMAR berjalan") => {
                    let _ = tx.send(line);
                    return;
                }
                Ok(_) => {}
            }
        }
    });
    rx.recv_timeout(timeout).ok()
}

#[test]
fn instans_kedua_di_sandbox_sama_ditolak() {
    let dir = std::env::temp_dir().join(format!(
        "semar-instance-lock-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut first = serve(&dir);
    let first_line = read_line_timeout(&mut first, Duration::from_secs(30));

    let mut second = serve(&dir);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = second.try_wait().expect("try_wait instans kedua") {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(30) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if status.is_none() {
        let _ = second.kill();
    }
    let _ = second.wait();
    let mut stderr = String::new();
    if let Some(mut pipe) = second.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    let _ = first.kill();
    let _ = first.wait();
    let _ = std::fs::remove_dir_all(&dir);

    let first_line = first_line.expect("instans pertama mencetak baris pembuka");
    assert!(
        first_line.starts_with("SEMAR berjalan"),
        "instans pertama tidak mulai: {first_line}"
    );
    assert!(
        status.is_some_and(|s| !s.success()),
        "instans kedua harus ditolak, stderr: {stderr}"
    );
    assert!(
        stderr.contains("sudah berjalan"),
        "alasan penolakan harus menyebut instans yang sudah berjalan: {stderr}"
    );
}
