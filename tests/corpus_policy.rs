//! Corpus policy/taint/replan: aksi berisiko langsung jalan
//! tanpa izin, sidik target stabil untuk audit, replan terlarang
//! per jenis, taint konten tak tepercaya, label target tanpa
//! bocoran isi.

use std::collections::BTreeSet;

use semar::command::{
    is_destructive_or_external, parse_command, reads_untrusted_content, target_label, Action,
};
use semar::engine::{replan_forbidden, target_fingerprint};
use semar::observe::Taint;

fn apps() -> BTreeSet<String> {
    ["firefox", "gedit"].iter().map(|s| s.to_string()).collect()
}

fn action(command: &str) -> Action {
    parse_command(command, &apps()).unwrap_or_else(|e| panic!("{command}: {e}"))
}

#[test]
fn langsung_0() {
    let a = action("jalankan firefox");
    assert!(!a.kind().is_empty(), "jalankan firefox");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_0() {
    assert_eq!(
        target_fingerprint(&action("jalankan firefox")),
        target_fingerprint(&action("jalankan firefox")),
        "jalankan firefox"
    );
}

#[test]
fn sidik_beda_0() {
    assert_ne!(
        target_fingerprint(&action("jalankan firefox")),
        target_fingerprint(&action("status")),
        "jalankan firefox"
    );
}

#[test]
fn label_audit_0() {
    let label = target_label(&action("jalankan firefox"));
    assert!(!label.is_empty(), "jalankan firefox");
}

#[test]
fn langsung_1() {
    let a = action("tutup firefox");
    assert!(!a.kind().is_empty(), "tutup firefox");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_1() {
    assert_eq!(
        target_fingerprint(&action("tutup firefox")),
        target_fingerprint(&action("tutup firefox")),
        "tutup firefox"
    );
}

#[test]
fn sidik_beda_1() {
    assert_ne!(
        target_fingerprint(&action("tutup firefox")),
        target_fingerprint(&action("status")),
        "tutup firefox"
    );
}

#[test]
fn label_audit_1() {
    let label = target_label(&action("tutup firefox"));
    assert!(!label.is_empty(), "tutup firefox");
}

#[test]
fn langsung_2() {
    let a = action("terminal git status");
    assert!(!a.kind().is_empty(), "terminal git status");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_2() {
    assert_eq!(
        target_fingerprint(&action("terminal git status")),
        target_fingerprint(&action("terminal git status")),
        "terminal git status"
    );
}

#[test]
fn sidik_beda_2() {
    assert_ne!(
        target_fingerprint(&action("terminal git status")),
        target_fingerprint(&action("status")),
        "terminal git status"
    );
}

#[test]
fn label_audit_2() {
    let label = target_label(&action("terminal git status"));
    assert!(!label.is_empty(), "terminal git status");
}

#[test]
fn langsung_3() {
    let a = action("ketik halo");
    assert!(!a.kind().is_empty(), "ketik halo");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_3() {
    assert_eq!(
        target_fingerprint(&action("ketik halo")),
        target_fingerprint(&action("ketik halo")),
        "ketik halo"
    );
}

#[test]
fn sidik_beda_3() {
    assert_ne!(
        target_fingerprint(&action("ketik halo")),
        target_fingerprint(&action("status")),
        "ketik halo"
    );
}

#[test]
fn label_audit_3() {
    let label = target_label(&action("ketik halo"));
    assert!(!label.is_empty(), "ketik halo");
}

#[test]
fn langsung_4() {
    let a = action("klik 100 200");
    assert!(!a.kind().is_empty(), "klik 100 200");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_4() {
    assert_eq!(
        target_fingerprint(&action("klik 100 200")),
        target_fingerprint(&action("klik 100 200")),
        "klik 100 200"
    );
}

#[test]
fn sidik_beda_4() {
    assert_ne!(
        target_fingerprint(&action("klik 100 200")),
        target_fingerprint(&action("status")),
        "klik 100 200"
    );
}

#[test]
fn label_audit_4() {
    let label = target_label(&action("klik 100 200"));
    assert!(!label.is_empty(), "klik 100 200");
}

#[test]
fn langsung_5() {
    let a = action("buka https://example.com");
    assert!(!a.kind().is_empty(), "buka https://example.com");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_5() {
    assert_eq!(
        target_fingerprint(&action("buka https://example.com")),
        target_fingerprint(&action("buka https://example.com")),
        "buka https://example.com"
    );
}

#[test]
fn sidik_beda_5() {
    assert_ne!(
        target_fingerprint(&action("buka https://example.com")),
        target_fingerprint(&action("status")),
        "buka https://example.com"
    );
}

#[test]
fn label_audit_5() {
    let label = target_label(&action("buka https://example.com"));
    assert!(!label.is_empty(), "buka https://example.com");
}

#[test]
fn langsung_6() {
    let a = action("catat belanja");
    assert!(!a.kind().is_empty(), "catat belanja");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_6() {
    assert_eq!(
        target_fingerprint(&action("catat belanja")),
        target_fingerprint(&action("catat belanja")),
        "catat belanja"
    );
}

#[test]
fn sidik_beda_6() {
    assert_ne!(
        target_fingerprint(&action("catat belanja")),
        target_fingerprint(&action("status")),
        "catat belanja"
    );
}

#[test]
fn label_audit_6() {
    let label = target_label(&action("catat belanja"));
    assert!(!label.is_empty(), "catat belanja");
}

#[test]
fn langsung_7() {
    let a = action("timer 5 menit istirahat");
    assert!(!a.kind().is_empty(), "timer 5 menit istirahat");
    assert!(!target_fingerprint(&a).is_empty());
}

#[test]
fn sidik_stabil_7() {
    assert_eq!(
        target_fingerprint(&action("timer 5 menit istirahat")),
        target_fingerprint(&action("timer 5 menit istirahat")),
        "timer 5 menit istirahat"
    );
}

#[test]
fn sidik_beda_7() {
    assert_ne!(
        target_fingerprint(&action("timer 5 menit istirahat")),
        target_fingerprint(&action("status")),
        "timer 5 menit istirahat"
    );
}

#[test]
fn label_audit_7() {
    let label = target_label(&action("timer 5 menit istirahat"));
    assert!(!label.is_empty(), "timer 5 menit istirahat");
}

#[test]
fn replan_terlarang_0() {
    assert!(replan_forbidden(&action("klik 100 200")), "klik 100 200");
}

#[test]
fn replan_terlarang_1() {
    assert!(
        replan_forbidden(&action("ambil screenshot sekarang")),
        "ambil screenshot sekarang"
    );
}

#[test]
fn replan_terlarang_2() {
    assert!(
        replan_forbidden(&action("salin judul tab")),
        "salin judul tab"
    );
}

#[test]
fn replan_terlarang_3() {
    assert!(replan_forbidden(&action("kunci layar")), "kunci layar");
}

#[test]
fn replan_terlarang_4() {
    assert!(
        replan_forbidden(&action("cek perintah status")),
        "cek perintah status"
    );
}

#[test]
fn replan_terlarang_5() {
    assert!(replan_forbidden(&action("daftar alias")), "daftar alias");
}

#[test]
fn replan_terlarang_6() {
    assert!(
        replan_forbidden(&action("ingat warna adalah biru")),
        "ingat warna adalah biru"
    );
}

#[test]
fn replan_terlarang_7() {
    assert!(
        replan_forbidden(&action("mode privasi mati")),
        "mode privasi mati"
    );
}

#[test]
fn replan_boleh_0() {
    assert!(!replan_forbidden(&action("status")), "status");
}

#[test]
fn replan_boleh_1() {
    assert!(!replan_forbidden(&action("buka firefox")), "buka firefox");
}

#[test]
fn replan_boleh_2() {
    assert!(!replan_forbidden(&action("daftar file")), "daftar file");
}

#[test]
fn replan_boleh_3() {
    assert!(!replan_forbidden(&action("volume naik")), "volume naik");
}

#[test]
fn replan_boleh_4() {
    assert!(!replan_forbidden(&action("cek baterai")), "cek baterai");
}

#[test]
fn replan_boleh_5() {
    assert!(
        !replan_forbidden(&action("tab berikutnya")),
        "tab berikutnya"
    );
}

#[test]
fn baca_tak_tepercaya_0() {
    assert!(
        reads_untrusted_content(&action("tab berikutnya")),
        "tab berikutnya"
    );
}

#[test]
fn baca_tak_tepercaya_1() {
    assert!(
        reads_untrusted_content(&action("baca catatan.txt")),
        "baca catatan.txt"
    );
}

#[test]
fn baca_tak_tepercaya_2() {
    assert!(
        reads_untrusted_content(&action("daftar file")),
        "daftar file"
    );
}

#[test]
fn baca_tak_tepercaya_3() {
    assert!(
        reads_untrusted_content(&action("daftar jendela")),
        "daftar jendela"
    );
}

#[test]
fn baca_tak_tepercaya_4() {
    assert!(
        reads_untrusted_content(&action("jendela aktif")),
        "jendela aktif"
    );
}

#[test]
fn baca_tak_tepercaya_5() {
    assert!(
        reads_untrusted_content(&action("terminal git status")),
        "terminal git status"
    );
}

#[test]
fn baca_tak_tepercaya_6() {
    assert!(
        reads_untrusted_content(&action("lihat memori")),
        "lihat memori"
    );
}

#[test]
fn bukan_baca_tak_tepercaya_0() {
    assert!(
        !reads_untrusted_content(&action("volume naik")),
        "volume naik"
    );
}

#[test]
fn bukan_baca_tak_tepercaya_1() {
    assert!(!reads_untrusted_content(&action("status")), "status");
}

#[test]
fn bukan_baca_tak_tepercaya_2() {
    assert!(
        !reads_untrusted_content(&action("cek baterai")),
        "cek baterai"
    );
}

#[test]
fn destruktif_eksternal_0() {
    assert!(
        is_destructive_or_external(&action("tutup firefox")),
        "tutup firefox"
    );
}

#[test]
fn destruktif_eksternal_1() {
    assert!(
        is_destructive_or_external(&action("buka https://example.com")),
        "buka https://example.com"
    );
}

#[test]
fn destruktif_eksternal_2() {
    assert!(
        is_destructive_or_external(&action("jalankan firefox")),
        "jalankan firefox"
    );
}

#[test]
fn destruktif_eksternal_3() {
    assert!(
        is_destructive_or_external(&action("ketik halo")),
        "ketik halo"
    );
}

#[test]
fn destruktif_eksternal_4() {
    assert!(
        is_destructive_or_external(&action("klik 100 200")),
        "klik 100 200"
    );
}

#[test]
fn destruktif_eksternal_5() {
    assert!(
        is_destructive_or_external(&action("terminal git status")),
        "terminal git status"
    );
}

#[test]
fn taint_0() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn taint_1() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn taint_2() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn taint_3() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn taint_4() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn taint_5() {
    let mut taint = Taint::new();
    assert!(!taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.mark_untrusted_read();
    assert!(taint.is_tainted(), "taint tidak lepas sendiri");
    taint.reset();
    assert!(!taint.is_tainted(), "reset hanya run baru");
}

#[test]
fn label_target_tanpa_bocor_0() {
    let label = target_label(&action("baca rahasia-pribadi.txt"));
    assert!(!label.contains("rahasia"), "{label}");
    assert!(!label.contains("pribadi"), "{label}");
}

#[test]
fn label_target_tanpa_bocor_1() {
    let label = target_label(&action("buka https://example.com/jalur/rahasia"));
    assert!(!label.contains("rahasia"), "{label}");
    assert!(!label.contains("pribadi"), "{label}");
}

#[test]
fn label_target_tanpa_bocor_2() {
    let label = target_label(&action("ketik isi rahasia pribadi"));
    assert!(!label.contains("rahasia"), "{label}");
    assert!(!label.contains("pribadi"), "{label}");
}

// ---- Tambahan sidik target/taint ----
#[test]
fn sidik_deterministik_0() {
    let a = action("jalankan firefox");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_0() {
    assert!(
        !action("jalankan firefox").kind().is_empty(),
        "jalankan firefox"
    );
}

#[test]
fn sidik_deterministik_1() {
    let a = action("tutup firefox");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_1() {
    assert!(!action("tutup firefox").kind().is_empty(), "tutup firefox");
}

#[test]
fn sidik_deterministik_2() {
    let a = action("terminal git status");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_2() {
    assert!(
        !action("terminal git status").kind().is_empty(),
        "terminal git status"
    );
}

#[test]
fn sidik_deterministik_3() {
    let a = action("ketik halo");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_3() {
    assert!(!action("ketik halo").kind().is_empty(), "ketik halo");
}

#[test]
fn sidik_deterministik_4() {
    let a = action("klik 100 200");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_4() {
    assert!(!action("klik 100 200").kind().is_empty(), "klik 100 200");
}

#[test]
fn sidik_deterministik_5() {
    let a = action("buka https://example.com");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_5() {
    assert!(
        !action("buka https://example.com").kind().is_empty(),
        "buka https://example.com"
    );
}

#[test]
fn sidik_deterministik_6() {
    let a = action("catat belanja");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_6() {
    assert!(!action("catat belanja").kind().is_empty(), "catat belanja");
}

#[test]
fn sidik_deterministik_7() {
    let a = action("timer 5 menit istirahat");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_7() {
    assert!(
        !action("timer 5 menit istirahat").kind().is_empty(),
        "timer 5 menit istirahat"
    );
}

#[test]
fn sidik_deterministik_8() {
    let a = action("tekan enter");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_8() {
    assert!(!action("tekan enter").kind().is_empty(), "tekan enter");
}

#[test]
fn sidik_deterministik_9() {
    let a = action("salin judul tab");
    assert_eq!(target_fingerprint(&a), target_fingerprint(&a));
}

#[test]
fn jenis_tercatat_9() {
    assert!(
        !action("salin judul tab").kind().is_empty(),
        "salin judul tab"
    );
}

#[test]
fn taint_run_baru_0() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_1() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_2() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_3() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_4() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_5() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_6() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_7() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_8() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}

#[test]
fn taint_run_baru_9() {
    let mut taint = Taint::new();
    taint.mark_untrusted_read();
    assert!(taint.is_tainted());
    taint.reset();
    assert!(!taint.is_tainted());
}
