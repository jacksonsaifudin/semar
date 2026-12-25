//! Corpus policy/izin/taint/replan: izin sekali pakai kedaluwarsa,
//! hash salah ditolak, replan terlarang per jenis, taint konten
//! tak tepercaya, label target tanpa bocoran isi.

use std::collections::BTreeSet;

use semar::approval::ApprovalStore;
use semar::command::{
    is_destructive_or_external, parse_command, reads_untrusted_content, target_label, Action,
};
use semar::engine::replan_forbidden;
use semar::observe::Taint;

fn apps() -> BTreeSet<String> {
    ["firefox", "gedit"].iter().map(|s| s.to_string()).collect()
}

fn action(command: &str) -> Action {
    parse_command(command, &apps()).unwrap_or_else(|e| panic!("{command}: {e}"))
}

#[test]
fn izin_sekali_pakai_0() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("jalankan firefox").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_0() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_0() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_0() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_1() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("tutup firefox"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("tutup firefox").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_1() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("tutup firefox"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_1() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("tutup firefox"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_1() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("tutup firefox"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_2() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("terminal git status"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("terminal git status").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_2() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("terminal git status"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_2() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("terminal git status"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_2() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("terminal git status"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_3() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("ketik halo"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("ketik halo").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_3() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("ketik halo"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_3() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("ketik halo"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_3() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("ketik halo"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_4() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("klik 100 200"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("klik 100 200").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_4() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("klik 100 200"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_4() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("klik 100 200"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_4() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("klik 100 200"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_5() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("buka https://example.com").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_5() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_5() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_5() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_6() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("catat belanja"), 1000).unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("catat belanja").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_6() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store.request(action("catat belanja"), 1000).unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_6() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store.request(action("catat belanja"), 1000).unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_6() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store.request(action("catat belanja"), 1000).unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_sekali_pakai_7() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert_eq!(store.pending_count(1000), 1);
    let approved = store.approve(&hash, 1001).unwrap();
    assert_eq!(approved.kind(), action("timer 5 menit istirahat").kind());
    assert!(
        store.approve(&hash, 1002).is_err(),
        "izin tidak bisa dipakai dua kali"
    );
    assert_eq!(store.pending_count(1002), 0);
}

#[test]
fn izin_kedaluwarsa_7() {
    let store = ApprovalStore::new(60);
    let (hash, _expires) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert!(
        store.approve(&hash, 1000 + 61).is_err(),
        "izin kedaluwarsa ditolak"
    );
}

#[test]
fn izin_hash_salah_7() {
    let store = ApprovalStore::new(120);
    let (_hash, _expires) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert!(store.approve("hash-yang-salah", 1001).is_err());
    assert_eq!(store.pending_count(1001), 1, "izin asli tetap menunggu");
}

#[test]
fn izin_tolak_7() {
    let store = ApprovalStore::new(120);
    let (hash, _expires) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert!(store.reject(&hash));
    assert!(store.approve(&hash, 1001).is_err());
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

// ---- Tambahan peek/clear/taint ----
#[test]
fn izin_peek_0() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_0() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("jalankan firefox"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_1() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("tutup firefox"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_1() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("tutup firefox"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_2() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("terminal git status"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_2() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("terminal git status"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_3() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("ketik halo"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_3() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("ketik halo"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_4() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("klik 100 200"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_4() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("klik 100 200"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_5() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_5() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store
        .request(action("buka https://example.com"), 1000)
        .unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_6() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("catat belanja"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_6() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("catat belanja"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_7() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_7() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store
        .request(action("timer 5 menit istirahat"), 1000)
        .unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_8() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("tekan enter"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_8() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("tekan enter"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
}

#[test]
fn izin_peek_9() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("salin judul tab"), 1000).unwrap();
    assert!(store.peek_action(&hash).is_some());
    assert_eq!(store.latest_hash(1000).as_deref(), Some(hash.as_str()));
}

#[test]
fn izin_bersihkan_9() {
    let store = ApprovalStore::new(120);
    let (hash, _e) = store.request(action("salin judul tab"), 1000).unwrap();
    assert_eq!(store.clear(), 1);
    assert!(store.approve(&hash, 1001).is_err());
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
