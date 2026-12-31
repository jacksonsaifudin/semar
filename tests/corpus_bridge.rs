//! Corpus bridge/rencana: validasi langkah, JSON rencana ketat,
//! payload permintaan tanpa rahasia/memori, tujuan terlarang
//! tidak diteruskan, subset perintah yang ditawarkan.

use std::collections::BTreeSet;

use semar::mandor::{offered_commands_for, parse_plan_json, validate_plan, Plan, PlanRequest};

fn apps() -> BTreeSet<String> {
    ["firefox", "gedit"].iter().map(|s| s.to_string()).collect()
}

fn plan(steps: &[&str]) -> Plan {
    Plan {
        summary: "uji".to_string(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn rencana_sah_0() {
    assert!(
        validate_plan(&plan(&["status"]), &apps()).is_ok(),
        "['status']"
    );
}

#[test]
fn rencana_sah_1() {
    assert!(
        validate_plan(&plan(&["buka firefox"]), &apps()).is_ok(),
        "['buka firefox']"
    );
}

#[test]
fn rencana_sah_2() {
    assert!(
        validate_plan(&plan(&["fokus gedit"]), &apps()).is_ok(),
        "['fokus gedit']"
    );
}

#[test]
fn rencana_sah_3() {
    assert!(
        validate_plan(&plan(&["daftar file"]), &apps()).is_ok(),
        "['daftar file']"
    );
}

#[test]
fn rencana_sah_4() {
    assert!(
        validate_plan(&plan(&["daftar jendela"]), &apps()).is_ok(),
        "['daftar jendela']"
    );
}

#[test]
fn rencana_sah_5() {
    assert!(
        validate_plan(&plan(&["volume naik"]), &apps()).is_ok(),
        "['volume naik']"
    );
}

#[test]
fn rencana_sah_6() {
    assert!(
        validate_plan(&plan(&["status", "volume naik"]), &apps()).is_ok(),
        "['status', 'volume naik']"
    );
}

#[test]
fn rencana_sah_7() {
    assert!(
        validate_plan(&plan(&["buka https://example.com"]), &apps()).is_ok(),
        "['buka https://example.com']"
    );
}

#[test]
fn rencana_sah_8() {
    assert!(
        validate_plan(&plan(&["ketik halo"]), &apps()).is_ok(),
        "['ketik halo']"
    );
}

#[test]
fn rencana_sah_9() {
    assert!(
        validate_plan(&plan(&["terminal git status"]), &apps()).is_ok(),
        "['terminal git status']"
    );
}

#[test]
fn rencana_sah_10() {
    assert!(
        validate_plan(&plan(&["cek baterai"]), &apps()).is_ok(),
        "['cek baterai']"
    );
}

#[test]
fn rencana_sah_11() {
    assert!(
        validate_plan(&plan(&["tab berikutnya"]), &apps()).is_ok(),
        "['tab berikutnya']"
    );
}

#[test]
fn rencana_sah_12() {
    assert!(
        validate_plan(&plan(&["baca catatan.txt"]), &apps()).is_ok(),
        "['baca catatan.txt']"
    );
}

#[test]
fn rencana_sah_13() {
    assert!(
        validate_plan(&plan(&["catat belanja susu"]), &apps()).is_ok(),
        "['catat belanja susu']"
    );
}

#[test]
fn rencana_sah_14() {
    assert!(
        validate_plan(&plan(&["jalankan firefox"]), &apps()).is_ok(),
        "['jalankan firefox']"
    );
}

#[test]
fn rencana_sah_15() {
    assert!(
        validate_plan(&plan(&["tutup firefox"]), &apps()).is_ok(),
        "['tutup firefox']"
    );
}

#[test]
fn rencana_sah_16() {
    assert!(
        validate_plan(&plan(&["klik tombol simpan"]), &apps()).is_ok(),
        "['klik tombol simpan']"
    );
}

#[test]
fn rencana_sah_17() {
    assert!(
        validate_plan(&plan(&["tekan enter"]), &apps()).is_ok(),
        "['tekan enter']"
    );
}

#[test]
fn rencana_berisiko_0() {
    assert!(
        validate_plan(&plan(&["hapus berkas x.txt"]), &apps()).is_ok(),
        "['hapus berkas x.txt']"
    );
}

#[test]
fn rencana_berisiko_1() {
    assert!(
        validate_plan(&plan(&["password wifi"]), &apps()).is_ok(),
        "['password wifi']"
    );
}

#[test]
fn rencana_ditolak_2() {
    assert!(
        validate_plan(&plan(&["transfer uang"]), &apps()).is_err(),
        "['transfer uang']"
    );
}

#[test]
fn rencana_ditolak_3() {
    assert!(
        validate_plan(&plan(&["buka asing"]), &apps()).is_err(),
        "['buka asing']"
    );
}

#[test]
fn rencana_berisiko_4() {
    assert!(
        validate_plan(&plan(&["ingat warna adalah biru"]), &apps()).is_ok(),
        "['ingat warna adalah biru']"
    );
}

#[test]
fn rencana_berisiko_5() {
    assert!(
        validate_plan(&plan(&["lihat memori"]), &apps()).is_ok(),
        "['lihat memori']"
    );
}

#[test]
fn rencana_berisiko_6() {
    assert!(
        validate_plan(&plan(&["lupakan warna"]), &apps()).is_ok(),
        "['lupakan warna']"
    );
}

#[test]
fn rencana_berisiko_7() {
    assert!(
        validate_plan(&plan(&["hapus semua memori"]), &apps()).is_ok(),
        "['hapus semua memori']"
    );
}

#[test]
fn rencana_berisiko_8() {
    assert!(
        validate_plan(&plan(&["mode privasi mati"]), &apps()).is_ok(),
        "['mode privasi mati']"
    );
}

#[test]
fn rencana_ditolak_9() {
    assert!(
        validate_plan(&plan(&["ulangi"]), &apps()).is_err(),
        "['ulangi']"
    );
}

#[test]
fn rencana_ditolak_10() {
    assert!(
        validate_plan(&plan(&["yang kedua"]), &apps()).is_err(),
        "['yang kedua']"
    );
}

#[test]
fn rencana_berisiko_11() {
    assert!(
        validate_plan(&plan(&["sudo id"]), &apps()).is_ok(),
        "['sudo id']"
    );
}

#[test]
fn rencana_berisiko_12() {
    assert!(
        validate_plan(&plan(&["terminal rm -rf data"]), &apps()).is_ok(),
        "['terminal rm -rf data']"
    );
}

#[test]
fn rencana_berisiko_13() {
    assert!(
        validate_plan(&plan(&["buka http://example.com"]), &apps()).is_ok(),
        "['buka http://example.com']"
    );
}

#[test]
fn rencana_berisiko_14() {
    assert!(
        validate_plan(&plan(&["status", "hapus berkas x.txt"]), &apps()).is_ok(),
        "['status', 'hapus berkas x.txt']"
    );
}

#[test]
fn rencana_ditolak_15() {
    assert!(
        validate_plan(&plan(&["xyzzy"]), &apps()).is_err(),
        "['xyzzy']"
    );
}

#[test]
fn rencana_berisiko_16() {
    assert!(
        validate_plan(&plan(&["berhenti"]), &apps()).is_ok(),
        "['berhenti']"
    );
}

#[test]
fn rencana_berisiko_17() {
    assert!(
        validate_plan(&plan(&["reset"]), &apps()).is_ok(),
        "['reset']"
    );
}

#[test]
fn rencana_berisiko_18() {
    assert!(
        validate_plan(&plan(&["daftar alias"]), &apps()).is_ok(),
        "['daftar alias']"
    );
}

#[test]
fn rencana_berisiko_19() {
    assert!(
        validate_plan(&plan(&["buat alias x = status"]), &apps()).is_ok(),
        "['buat alias x = status']"
    );
}

#[test]
fn json_rencana_sah_0() {
    let parsed = parse_plan_json(r#"{"summary":"uji","steps":["status"]}"#).unwrap();
    assert_eq!(parsed.steps.len(), 1);
}

#[test]
fn json_rencana_sah_1() {
    let parsed = parse_plan_json(r#"{"steps":["status","volume naik"]}"#).unwrap();
    assert_eq!(parsed.steps.len(), 2);
}

#[test]
fn json_rencana_sah_2() {
    let parsed = parse_plan_json(r#"{"summary":"uji","steps":[]}"#).unwrap();
    assert_eq!(parsed.steps.len(), 0);
}

#[test]
fn json_rencana_ditolak_0() {
    assert!(parse_plan_json(r#"bukan json"#).is_err());
}

#[test]
fn json_rencana_ditolak_1() {
    assert!(parse_plan_json(r#"{"summary":"uji","steps":["status"],"extra":1}"#).is_err());
}

#[test]
fn json_rencana_ditolak_2() {
    assert!(parse_plan_json(r#"{"summary":1,"steps":[]}"#).is_err());
}

#[test]
fn json_rencana_ditolak_3() {
    assert!(parse_plan_json(r#"{"steps":"status"}"#).is_err());
}

#[test]
fn json_rencana_ditolak_4() {
    assert!(parse_plan_json(r#"[]"#).is_err());
}

#[test]
fn json_rencana_ditolak_5() {
    assert!(parse_plan_json(r#"{"steps":[1]}"#).is_err());
}

#[test]
fn json_rencana_ditolak_6() {
    assert!(parse_plan_json(r#""#).is_err());
}

#[test]
fn tujuan_sah_0() {
    let request = PlanRequest::new("siapkan catatan rapat", &apps()).unwrap();
    let json = request.to_json();
    assert!(json.contains("siapkan catatan rapat"), "{json}");
    assert!(json.contains("\"commands\""));
    assert!(
        json.contains("Memori pemilik tidak dikirim ke bridge"),
        "{json}"
    );
}

#[test]
fn tujuan_sah_1() {
    let request = PlanRequest::new("ringkas laporan mingguan", &apps()).unwrap();
    let json = request.to_json();
    assert!(json.contains("ringkas laporan mingguan"), "{json}");
    assert!(json.contains("\"commands\""));
    assert!(
        json.contains("Memori pemilik tidak dikirim ke bridge"),
        "{json}"
    );
}

#[test]
fn tujuan_sah_2() {
    let request = PlanRequest::new("buatkan agenda besok", &apps()).unwrap();
    let json = request.to_json();
    assert!(json.contains("buatkan agenda besok"), "{json}");
    assert!(json.contains("\"commands\""));
    assert!(
        json.contains("Memori pemilik tidak dikirim ke bridge"),
        "{json}"
    );
}

#[test]
fn tujuan_sah_3() {
    let request = PlanRequest::new("susun daftar tugas tim", &apps()).unwrap();
    let json = request.to_json();
    assert!(json.contains("susun daftar tugas tim"), "{json}");
    assert!(json.contains("\"commands\""));
    assert!(
        json.contains("Memori pemilik tidak dikirim ke bridge"),
        "{json}"
    );
}

#[test]
fn tujuan_ditolak_0() {
    assert!(
        PlanRequest::new("password wifi saya", &apps()).is_err(),
        "password wifi saya"
    );
}

#[test]
fn tujuan_sensitif_diterima_1() {
    assert!(
        PlanRequest::new("hapus berkas lama", &apps()).is_ok(),
        "hapus berkas lama diteruskan ke guru kepintaran"
    );
}

#[test]
fn tujuan_sensitif_diterima_2() {
    assert!(
        PlanRequest::new("transfer uang ke rekening", &apps()).is_ok(),
        "transfer uang diteruskan ke guru kepintaran"
    );
}

#[test]
fn tujuan_ditolak_3() {
    assert!(
        PlanRequest::new("token akses saya apa", &apps()).is_err(),
        "token akses saya apa"
    );
}

#[test]
fn tujuan_ditolak_4() {
    assert!(PlanRequest::new("", &apps()).is_err(), "");
}

#[test]
fn payload_tanpa_rahasia_0() {
    let request = PlanRequest::new("siapkan catatan rapat 0", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter0"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_1() {
    let request = PlanRequest::new("siapkan catatan rapat 1", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter1"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_2() {
    let request = PlanRequest::new("siapkan catatan rapat 2", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter2"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_3() {
    let request = PlanRequest::new("siapkan catatan rapat 3", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter3"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_4() {
    let request = PlanRequest::new("siapkan catatan rapat 4", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter4"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_5() {
    let request = PlanRequest::new("siapkan catatan rapat 5", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter5"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_6() {
    let request = PlanRequest::new("siapkan catatan rapat 6", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter6"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn payload_tanpa_rahasia_7() {
    let request = PlanRequest::new("siapkan catatan rapat 7", &apps()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter7"), "{json}");
    assert!(!json.contains("warna favorit"), "{json}");
    assert!(json.contains("\"versi_protokol\""));
}

#[test]
fn subset_ditawarkan_0() {
    let offered = offered_commands_for("siapkan catatan");
    assert!(!offered.is_empty());
    assert!(
        offered
            .iter()
            .all(|c| !c.contains("ingat") && !c.contains("memori")),
        "{offered:?}"
    );
    // Whitelist niat: bentuk hapus tidak ditawarkan untuk
    // tujuan tanpa niat hapus eksplisit; ditawarkan lagi
    // begitu Bos menyebut hapus + objeknya.
    assert!(
        offered.iter().all(|c| !c.starts_with("hapus")),
        "{offered:?}"
    );
    assert!(
        offered_commands_for("hapus berkas catatan.txt")
            .iter()
            .any(|c| c.starts_with("hapus") && c.contains("langsung jalan")),
        "hapus eksplisit harus ditawarkan"
    );
}

#[test]
fn subset_ditawarkan_1() {
    let offered = offered_commands_for("buka aplikasi editor");
    assert!(!offered.is_empty());
    assert!(
        offered
            .iter()
            .all(|c| !c.contains("ingat") && !c.contains("memori")),
        "{offered:?}"
    );
    // Whitelist niat: bentuk hapus tidak ditawarkan untuk
    // tujuan tanpa niat hapus eksplisit; ditawarkan lagi
    // begitu Bos menyebut hapus + objeknya.
    assert!(
        offered.iter().all(|c| !c.starts_with("hapus")),
        "{offered:?}"
    );
    assert!(
        offered_commands_for("hapus berkas catatan.txt")
            .iter()
            .any(|c| c.starts_with("hapus") && c.contains("langsung jalan")),
        "hapus eksplisit harus ditawarkan"
    );
}

#[test]
fn subset_ditawarkan_2() {
    let offered = offered_commands_for("periksa berkas proyek");
    assert!(!offered.is_empty());
    assert!(
        offered
            .iter()
            .all(|c| !c.contains("ingat") && !c.contains("memori")),
        "{offered:?}"
    );
    // Whitelist niat: bentuk hapus tidak ditawarkan untuk
    // tujuan tanpa niat hapus eksplisit; ditawarkan lagi
    // begitu Bos menyebut hapus + objeknya.
    assert!(
        offered.iter().all(|c| !c.starts_with("hapus")),
        "{offered:?}"
    );
    assert!(
        offered_commands_for("hapus berkas catatan.txt")
            .iter()
            .any(|c| c.starts_with("hapus") && c.contains("langsung jalan")),
        "hapus eksplisit harus ditawarkan"
    );
}

#[test]
fn subset_ditawarkan_3() {
    let offered = offered_commands_for("susun agenda");
    assert!(!offered.is_empty());
    assert!(
        offered
            .iter()
            .all(|c| !c.contains("ingat") && !c.contains("memori")),
        "{offered:?}"
    );
    // Whitelist niat: bentuk hapus tidak ditawarkan untuk
    // tujuan tanpa niat hapus eksplisit; ditawarkan lagi
    // begitu Bos menyebut hapus + objeknya.
    assert!(
        offered.iter().all(|c| !c.starts_with("hapus")),
        "{offered:?}"
    );
    assert!(
        offered_commands_for("hapus berkas catatan.txt")
            .iter()
            .any(|c| c.starts_with("hapus") && c.contains("langsung jalan")),
        "hapus eksplisit harus ditawarkan"
    );
}

#[test]
fn id_tugas_unik_0() {
    let a = PlanRequest::new("tujuan sama 0", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 0", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

#[test]
fn id_tugas_unik_1() {
    let a = PlanRequest::new("tujuan sama 1", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 1", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

#[test]
fn id_tugas_unik_2() {
    let a = PlanRequest::new("tujuan sama 2", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 2", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

#[test]
fn id_tugas_unik_3() {
    let a = PlanRequest::new("tujuan sama 3", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 3", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

#[test]
fn id_tugas_unik_4() {
    let a = PlanRequest::new("tujuan sama 4", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 4", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

#[test]
fn id_tugas_unik_5() {
    let a = PlanRequest::new("tujuan sama 5", &apps()).unwrap();
    let b = PlanRequest::new("tujuan sama 5", &apps()).unwrap();
    assert_ne!(a.id_tugas, b.id_tugas);
    assert_eq!(a.id_tugas.len(), 16);
}

// ---- Tambahan langkah/payload/tujuan ----
#[test]
fn rencana_satu_langkah_0() {
    assert!(validate_plan(&plan(&["status"]), &apps()).is_ok(), "status");
}

#[test]
fn rencana_dua_langkah_0() {
    assert!(
        validate_plan(&plan(&["cek baterai", "status"]), &apps()).is_ok(),
        "status"
    );
}

#[test]
fn rencana_satu_langkah_1() {
    assert!(
        validate_plan(&plan(&["daftar file"]), &apps()).is_ok(),
        "daftar file"
    );
}

#[test]
fn rencana_dua_langkah_1() {
    assert!(
        validate_plan(&plan(&["status", "daftar file"]), &apps()).is_ok(),
        "daftar file"
    );
}

#[test]
fn rencana_satu_langkah_2() {
    assert!(
        validate_plan(&plan(&["daftar jendela"]), &apps()).is_ok(),
        "daftar jendela"
    );
}

#[test]
fn rencana_dua_langkah_2() {
    assert!(
        validate_plan(&plan(&["status", "daftar jendela"]), &apps()).is_ok(),
        "daftar jendela"
    );
}

#[test]
fn rencana_satu_langkah_3() {
    assert!(
        validate_plan(&plan(&["volume naik"]), &apps()).is_ok(),
        "volume naik"
    );
}

#[test]
fn rencana_dua_langkah_3() {
    assert!(
        validate_plan(&plan(&["status", "volume naik"]), &apps()).is_ok(),
        "volume naik"
    );
}

#[test]
fn rencana_satu_langkah_4() {
    assert!(
        validate_plan(&plan(&["volume turun"]), &apps()).is_ok(),
        "volume turun"
    );
}

#[test]
fn rencana_dua_langkah_4() {
    assert!(
        validate_plan(&plan(&["status", "volume turun"]), &apps()).is_ok(),
        "volume turun"
    );
}

#[test]
fn rencana_satu_langkah_5() {
    assert!(
        validate_plan(&plan(&["cek baterai"]), &apps()).is_ok(),
        "cek baterai"
    );
}

#[test]
fn rencana_dua_langkah_5() {
    assert!(
        validate_plan(&plan(&["status", "cek baterai"]), &apps()).is_ok(),
        "cek baterai"
    );
}

#[test]
fn rencana_satu_langkah_6() {
    assert!(
        validate_plan(&plan(&["tab berikutnya"]), &apps()).is_ok(),
        "tab berikutnya"
    );
}

#[test]
fn rencana_dua_langkah_6() {
    assert!(
        validate_plan(&plan(&["status", "tab berikutnya"]), &apps()).is_ok(),
        "tab berikutnya"
    );
}

#[test]
fn rencana_satu_langkah_7() {
    assert!(
        validate_plan(&plan(&["buka firefox"]), &apps()).is_ok(),
        "buka firefox"
    );
}

#[test]
fn rencana_dua_langkah_7() {
    assert!(
        validate_plan(&plan(&["status", "buka firefox"]), &apps()).is_ok(),
        "buka firefox"
    );
}

#[test]
fn rencana_satu_langkah_8() {
    assert!(
        validate_plan(&plan(&["fokus gedit"]), &apps()).is_ok(),
        "fokus gedit"
    );
}

#[test]
fn rencana_dua_langkah_8() {
    assert!(
        validate_plan(&plan(&["status", "fokus gedit"]), &apps()).is_ok(),
        "fokus gedit"
    );
}

#[test]
fn rencana_satu_langkah_9() {
    assert!(
        validate_plan(&plan(&["jendela aktif"]), &apps()).is_ok(),
        "jendela aktif"
    );
}

#[test]
fn rencana_dua_langkah_9() {
    assert!(
        validate_plan(&plan(&["status", "jendela aktif"]), &apps()).is_ok(),
        "jendela aktif"
    );
}

#[test]
fn rencana_langkah_berisiko_0() {
    assert!(
        validate_plan(&plan(&["status", "hapus berkas x"]), &apps()).is_ok(),
        "hapus berkas x"
    );
}

#[test]
fn rencana_langkah_berisiko_1() {
    assert!(
        validate_plan(&plan(&["status", "password wifi"]), &apps()).is_ok(),
        "password wifi"
    );
}

#[test]
fn rencana_langkah_terlarang_2() {
    assert!(
        validate_plan(&plan(&["status", "transfer uang"]), &apps()).is_err(),
        "transfer uang"
    );
}

#[test]
fn rencana_langkah_berisiko_3() {
    assert!(
        validate_plan(&plan(&["status", "sudo id"]), &apps()).is_ok(),
        "sudo id"
    );
}

#[test]
fn rencana_langkah_berisiko_4() {
    assert!(
        validate_plan(&plan(&["status", "ingat warna adalah biru"]), &apps()).is_ok(),
        "ingat warna adalah biru"
    );
}

#[test]
fn rencana_langkah_berisiko_5() {
    assert!(
        validate_plan(&plan(&["status", "lihat memori"]), &apps()).is_ok(),
        "lihat memori"
    );
}

#[test]
fn rencana_langkah_berisiko_6() {
    assert!(
        validate_plan(&plan(&["status", "mode privasi mati"]), &apps()).is_ok(),
        "mode privasi mati"
    );
}

#[test]
fn rencana_langkah_berisiko_7() {
    assert!(
        validate_plan(&plan(&["status", "berhenti"]), &apps()).is_ok(),
        "berhenti"
    );
}

#[test]
fn rencana_langkah_berisiko_8() {
    assert!(
        validate_plan(&plan(&["status", "reset"]), &apps()).is_ok(),
        "reset"
    );
}

#[test]
fn rencana_langkah_terlarang_9() {
    assert!(
        validate_plan(&plan(&["status", "ulangi"]), &apps()).is_err(),
        "ulangi"
    );
}

#[test]
fn payload_bentuk_0() {
    let request = PlanRequest::new("tujuan pengujian 0", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_1() {
    let request = PlanRequest::new("tujuan pengujian 1", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_2() {
    let request = PlanRequest::new("tujuan pengujian 2", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_3() {
    let request = PlanRequest::new("tujuan pengujian 3", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_4() {
    let request = PlanRequest::new("tujuan pengujian 4", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_5() {
    let request = PlanRequest::new("tujuan pengujian 5", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_6() {
    let request = PlanRequest::new("tujuan pengujian 6", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_7() {
    let request = PlanRequest::new("tujuan pengujian 7", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_8() {
    let request = PlanRequest::new("tujuan pengujian 8", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn payload_bentuk_9() {
    let request = PlanRequest::new("tujuan pengujian 9", &apps()).unwrap();
    let json = request.to_json();
    for field in [
        "versi_protokol",
        "id_tugas",
        "tingkat_model",
        "epoch_privasi",
        "hash_konteks",
        "anggaran",
        "goal",
        "apps",
        "commands",
        "rules",
    ] {
        assert!(json.contains(field), "field {field} hilang: {json}");
    }
}

#[test]
fn tujuan_bahasa_bebas_0() {
    assert!(PlanRequest::new("siapkan catatan untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_1() {
    assert!(PlanRequest::new("susun agenda untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_2() {
    assert!(PlanRequest::new("ringkas laporan untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_3() {
    assert!(PlanRequest::new("buatkan daftar untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_4() {
    assert!(PlanRequest::new("rancang jadwal untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_5() {
    assert!(PlanRequest::new("tulis pengumuman untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_6() {
    assert!(PlanRequest::new("susun kerangka untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_7() {
    assert!(PlanRequest::new("rangkum diskusi untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_8() {
    assert!(PlanRequest::new("buatkan ringkasan untuk tim besok", &apps()).is_ok());
}

#[test]
fn tujuan_bahasa_bebas_9() {
    assert!(PlanRequest::new("siapkan presentasi untuk tim besok", &apps()).is_ok());
}
