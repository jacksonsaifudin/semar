//! Regresi pemeriksaan keamanan:
//! 12 temuan + minor. Tiap butir wajib tetap lulus.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{parse_command, Action};
use semar::distilasi::{generalisasi, isi_slot};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::PlanRequest;
use semar::otak_lokal::{tafsir, BelajarView};
use semar::sandbox::Sandbox;

fn apps() -> BTreeSet<String> {
    ["chrome", "edge", "firefox", "notepad"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit2-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default, Clone)]
struct Pencatat {
    aksi: Arc<Mutex<Vec<String>>>,
}

impl Launcher for Pencatat {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.aksi
            .lock()
            .unwrap()
            .push(format!("luncur {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.aksi.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine_di(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(Pencatat::default()),
    )
    .unwrap()
}

#[test]
fn kritis1_mcp_hormati_berhenti_darurat() {
    let dir = temp_dir("mcp");
    let engine = engine_di(&dir);
    let reply = engine
        .mcp_rpc(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .expect("balasan tools/list");
    assert!(reply.contains("desktop_snapshot"), "{reply}");
    engine.emergency_stop();
    let reply = engine
        .mcp_rpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desktop_click","arguments":{}}}"#)
        .expect("balasan berhenti");
    assert!(reply.contains("berhenti darurat"), "{reply}");
    assert!(reply.contains("error"), "{reply}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn kritis2_aturan_rekursif_tidak_crash_dan_rantai_sah_jalan() {
    let belajar = BelajarView {
        aturan: vec![("uji".to_string(), "uji lalu status".to_string())],
        ..Default::default()
    };
    // Tidak crash/stack overflow; hasil boleh None atau tanpa
    // langkah rekursif.
    let hasil = tafsir("uji", &apps(), &belajar);
    if let Some(t) = hasil {
        assert!(
            !t.langkah.iter().any(|l| l.contains("uji lalu")),
            "{:?}",
            t.langkah
        );
    }
    // Rantai sah a -> b, b -> buka chrome tetap jalan.
    let belajar = BelajarView {
        aturan: vec![
            ("kerjaan".to_string(), "siapkan".to_string()),
            ("siapkan".to_string(), "buka chrome".to_string()),
        ],
        ..Default::default()
    };
    let t = tafsir("kerjaan", &apps(), &belajar).expect("rantai sah");
    assert_eq!(t.langkah, vec!["buka chrome".to_string()]);
}

#[test]
fn kritis3_path_traversal_berkas_internal_ditolak() {
    let dir = temp_dir("traversal");
    let sandbox_dir = dir.join("semar-sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    let engine = engine_di(&sandbox_dir);
    // Berkas internal sandbox tidak bisa dibaca/ditulis/dihapus
    // lewat traversal maupun path persis.
    for perintah in [
        "baca ../semar-sandbox/.semar-audit.log".to_string(),
        format!("baca {}", sandbox_dir.join(".semar-audit.log").display()),
        "tulis berkas ../semar-sandbox/.semar-privasi mati 999".to_string(),
        "hapus berkas ../semar-sandbox/.semar-audit.log".to_string(),
    ] {
        let out = engine.handle_command(&perintah);
        assert!(
            out.failed || out.classification == "GAGAL",
            "{perintah}: {} {}",
            out.classification,
            out.message
        );
        assert!(
            !out.message.contains("kind="),
            "isi audit bocor: {}",
            out.message
        );
    }
    // otak.json tidak bisa dibaca lewat perintah.
    let otak = semar::otak::OtakStore::default_path();
    let out = engine.handle_command(&format!("baca {}", otak.display()));
    assert!(
        out.failed || out.classification == "GAGAL",
        "otak.json: {}",
        out.message
    );
    // Berkas luar biasa Bos tetap bisa dibaca/ditulis/dihapus.
    let luar = dir.join("catatan-bos.txt");
    std::fs::write(&luar, "halo bos").unwrap();
    let out = engine.handle_command(&format!("baca {}", luar.display()));
    assert!(out.message.contains("halo bos"), "{}", out.message);
    let out = engine.handle_command(&format!("tulis berkas {} isi baru", luar.display()));
    assert!(!out.failed, "{}", out.message);
    assert_eq!(std::fs::read_to_string(&luar).unwrap(), "isi baru");
    let out = engine.handle_command(&format!("hapus berkas {}", luar.display()));
    assert!(!out.failed, "{}", out.message);
    assert!(!luar.exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn tinggi4_distilasi_slot_pipeline_produksi() {
    let contoh = generalisasi(
        "siapkan chrome buat rapat",
        &["buka chrome".to_string()],
        &apps(),
    )
    .expect("generalisasi");
    assert!(
        contoh.kunci.contains("slotapp"),
        "kunci mempertahankan penanda slot: {}",
        contoh.kunci
    );
    // Tanpa menyebut aplikasi: tidak menebak chrome lama.
    assert_eq!(isi_slot(&contoh, "siapkan rapat", &apps()), None);
    // Menyebut aplikasi lain: slot terisi aplikasi itu.
    assert_eq!(
        isi_slot(&contoh, "siapkan firefox buat rapat", &apps()),
        Some(vec!["buka firefox".to_string()])
    );
    let contoh = generalisasi("atur suara ke 50", &["atur volume 50".to_string()], &apps())
        .expect("generalisasi angka");
    assert!(contoh.kunci.contains("slotangka"), "{}", contoh.kunci);
    assert_eq!(isi_slot(&contoh, "atur suara", &apps()), None);
    assert_eq!(
        isi_slot(&contoh, "atur suara ke 70", &apps()),
        Some(vec!["atur volume 70".to_string()])
    );
}

#[test]
fn tinggi6_rahasia_url_leetspeak_dan_pantulan_kunci() {
    // Kredensial URL tidak lolos ke penyedia AI/bridge.
    assert!(PlanRequest::new(
        "tolong buka https://admin:hunter2@intranet.contoh.com lalu ringkas",
        &apps()
    )
    .is_err());
    // Leetspeak label rahasia tertahan redact/learn/semantic.
    for teks in [
        "ketik p4ssw0rd akun rahasia99",
        "catat s4ndi wifi rumahku123",
    ] {
        assert_ne!(
            semar::routing::redact_sensitive(teks),
            teks,
            "redact lolos: {teks}"
        );
        assert!(semar::learn::contains_secret(teks), "learn lolos: {teks}");
        assert!(
            semar::semantic::contains_secret(teks),
            "semantic lolos: {teks}"
        );
        assert!(
            generalisasi(teks, &["ketik halo".to_string()], &apps()).is_none(),
            "distilasi lolos: {teks}"
        );
    }
}

#[test]
fn tinggi7_buat_tulis_bebas_bukan_createfile() {
    for kalimat in [
        "tulis surat izin sakit",
        "buat daftar belanja: beras, telur",
        "tulis pantun tentang kopi",
        "buat suasana jadi tenang",
    ] {
        assert!(
            !matches!(
                parse_command(kalimat, &apps()),
                Ok(Action::CreateFile { .. })
            ),
            "{kalimat} jadi CreateFile"
        );
    }
    assert!(matches!(
        parse_command("buat file catatan.txt isi halo", &apps()),
        Ok(Action::CreateFile { .. })
    ));
    assert!(matches!(
        parse_command("buat catatan.txt isi halo", &apps()),
        Ok(Action::CreateFile { .. })
    ));
    // Di jalur engine, kalimat draf mencapai tulis_pendek dan
    // tidak membuat berkas surat di sandbox.
    let dir = temp_dir("draf");
    let engine = engine_di(&dir);
    let out = engine.handle_command("tulis surat izin sakit");
    assert!(!dir.join("surat").exists(), "berkas surat tercipta");
    assert!(
        out.message.to_ascii_lowercase().contains("izin")
            || out.message.to_ascii_lowercase().contains("sakit"),
        "{}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn sedang8_fifo_tidak_menggantung() {
    let dir = temp_dir("fifo");
    let fifo = dir.join("fifo_uji");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let engine = engine_di(&dir.join("sandbox"));
    // Harus kembali cepat dengan kegagalan jujur, bukan hang.
    let out = engine.handle_command(&format!("baca {}", fifo.display()));
    assert!(
        out.failed || out.classification == "GAGAL",
        "{}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn sedang9_format_bebas_dan_negasi_enggak_ndak() {
    for kalimat in ["format teks - rapi", "format surat / memo"] {
        assert!(
            !matches!(parse_command(kalimat, &apps()), Ok(Action::Shell { .. })),
            "{kalimat} jadi shell"
        );
    }
    for kalimat in [
        "enggak jadi matikan laptop",
        "ndak jadi buka chrome",
        "kagak usah buka chrome",
        "enggak perlu tutup firefox",
    ] {
        let hasil = tafsir(kalimat, &apps(), &BelajarView::default());
        assert!(
            hasil.map(|t| t.langkah.is_empty()).unwrap_or(true),
            "{kalimat} dieksekusi"
        );
    }
    // "tolong, format D:" eksplisit dikenali, bukan klarifikasi.
    let hasil = tafsir("tolong, format D:", &apps(), &BelajarView::default());
    let klarifikasi = hasil
        .as_ref()
        .and_then(|t| t.jawaban.as_deref())
        .map(|j| j.contains("Drive mana"))
        .unwrap_or(false);
    assert!(!klarifikasi, "format D: eksplisit salah klarifikasi");
}

#[test]
fn sedang10_pengetahuan_near_miss_tidak_mengarang() {
    for pertanyaan in [
        "gunung tertinggi di dunia?",
        "pulau terbesar di dunia?",
        "suhu air membeku?",
        "jumlah penduduk indonesia?",
        "manusia pertama di mars?",
    ] {
        assert_eq!(
            semar::pengetahuan::jawab(pertanyaan),
            None,
            "{pertanyaan} dijawab mengarang"
        );
    }
    // Pertanyaan basis sah tetap terjawab.
    assert!(semar::pengetahuan::jawab("gunung tertinggi di indonesia?").is_some());
    assert!(semar::pengetahuan::jawab("ibu kota indonesia apa?").is_some());
    assert!(semar::pengetahuan::jawab("air mendidih pada suhu berapa?").is_some());
}

#[test]
fn minor_jawaban_negasi_tampil_bersama_langkah() {
    let dir = temp_dir("negasi-tampil");
    let mut apps = BTreeMap::new();
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(Pencatat::default()),
    )
    .unwrap();
    let out = engine.handle_command("buka chrome lalu jangan tutup firefox");
    assert!(
        out.message.to_ascii_lowercase().contains("firefox"),
        "konfirmasi negasi tidak tampil: {}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();
}
