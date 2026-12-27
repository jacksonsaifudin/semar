//! Regresi pemeriksaan: redaksi persist,
//! tautan berkas persist, wave, memori temporal, sandbox/alias.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use semar::alias::{load_aliases, save_aliases};
use semar::distilasi::isi_slot;
use semar::engine::{Engine, Launcher};
use semar::memory_temporal::{fnv1a, ProfileKind, TemporalMemory};
use semar::persist::{contains_secret, redact_secrets, PersistStore, StoreKind};
use semar::sandbox::Sandbox;
use semar::wave::WaveState;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit3b-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn apps() -> BTreeSet<String> {
    ["chrome", "firefox"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

// ---------------------------------------------------------- butir 2

#[test]
fn redaksi_label_baru_kartu_dan_kutip_multikata() {
    let kasus: &[(&str, &str)] = &[
        ("pwd=SandikuKuat9", "SandikuKuat9"),
        ("passphrase: frasa-kuat-sekali", "frasa-kuat-sekali"),
        ("passcode 847291", "847291"),
        ("cvv 731", "731"),
        ("mnemonic: alpha bravo charlie", "alpha"),
        ("seed phrase: alpha bravo charlie delta", "alpha"),
        ("rahasia: JanganBocor9", "JanganBocor9"),
        ("kredensial=AkunKuat123", "AkunKuat123"),
        ("ktp 3201234567890001", "3201234567890001"),
        ("nik: 3201234567890002", "3201234567890002"),
        // Kartu bertitik dan 15 digit (Amex, Luhn-valid).
        ("kartu 4111.1111.1111.1111 tercatat", "4111.1111.1111.1111"),
        ("kartu 378282246310005 tercatat", "378282246310005"),
        ("kartu 3782 822463 10005 tercatat", "3782 822463 10005"),
        // Nilai berkutip multi-kata teredaksi penuh.
        (
            "password=\"rahasia besar banget\" selesai",
            "rahasia besar banget",
        ),
        (
            "password='kata sandi panjangku' selesai",
            "kata sandi panjangku",
        ),
    ];
    for (teks, rahasia) in kasus {
        let (bersih, berubah) = redact_secrets(teks);
        assert!(berubah, "harus berubah: {teks:?}");
        assert!(
            !bersih.contains(rahasia),
            "rahasia bocor {rahasia:?} di {bersih:?} dari {teks:?}"
        );
        assert!(contains_secret(teks), "contains_secret {teks:?}");
    }
    // Kata sesudah kutip penutup tidak ikut hilang.
    let (bersih, _) = redact_secrets("password=\"rahasia besar banget\" selesai");
    assert!(bersih.ends_with("selesai"), "{bersih}");
    assert!(
        !bersih.contains("besar") && !bersih.contains("banget"),
        "{bersih}"
    );

    // 15 digit non-Luhn bukan kartu: tidak diredaksi.
    let jinak = "nomor pesanan 123456789012345 tercatat";
    let (bersih, berubah) = redact_secrets(jinak);
    assert_eq!(bersih, jinak);
    assert!(!berubah);
    assert!(!contains_secret(jinak));
}

#[test]
fn temporal_nilai_dinilai_bersama_subject_predicate() {
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(10, "ketik", "catatan bos");
    mem.assert_fact(
        "bank",
        "pin",
        "123456",
        "ingat fakta bank pin 123456",
        10,
        10,
        ep,
        ProfileKind::General,
        None,
    );
    mem.assert_fact(
        "gmail",
        "password",
        "rahasiaku",
        "gmail password rahasiaku",
        10,
        10,
        ep,
        ProfileKind::General,
        None,
    );
    mem.assert_fact(
        "kota",
        "tinggal",
        "semarang",
        "kota tinggal semarang",
        10,
        10,
        ep,
        ProfileKind::Static,
        None,
    );
    let disk = mem.serialize_for_disk();
    assert!(!disk.contains("123456"), "pin mendarat mentah:\n{disk}");
    assert!(
        !disk.contains("rahasiaku"),
        "password mendarat mentah:\n{disk}"
    );
    assert!(disk.contains("semarang"), "fakta jinak hilang:\n{disk}");
    // Bentuk disk tetap sah dimuat ulang.
    let pulih = TemporalMemory::deserialize(&disk).unwrap();
    assert_eq!(pulih.fact_count(), 3);
    assert_eq!(
        pulih
            .current("kota", "tinggal", 20)
            .map(|f| f.value.as_str()),
        Some("semarang")
    );
}

// ---------------------------------------------------------- butir 3

#[cfg(unix)]
#[test]
fn persist_tautan_tidak_diikuti_dan_target_eksternal_utuh() {
    use std::os::unix::fs::symlink;

    // Karantina hardlink/symlink ke berkas eksternal: scrub
    // mencabut nama di toko tanpa menimpa nol target eksternal.
    for jenis in ["hardlink", "symlink"] {
        let dir = temp_dir(jenis);
        let luar = temp_dir(&format!("{jenis}-luar"));
        let target = luar.join("penting.txt");
        std::fs::write(&target, "ISI EKSTERNAL UTUH").unwrap();
        let (mut store, _) = PersistStore::open(&dir, StoreKind::Learn).unwrap();
        store.put("kunci", "nilai", 1).unwrap();
        store.save().unwrap();
        let karantina = dir.join("learn.semar.corrupt-1");
        if jenis == "hardlink" {
            std::fs::hard_link(&target, &karantina).unwrap();
        } else {
            symlink(&target, &karantina).unwrap();
        }
        assert_eq!(store.scrub_quarantines().unwrap(), 1);
        assert!(!karantina.exists(), "{jenis}: karantina masih ada");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "ISI EKSTERNAL UTUH",
            "{jenis}: target eksternal tertimpa"
        );
        std::fs::remove_dir_all(dir).ok();
        std::fs::remove_dir_all(luar).ok();
    }

    // Muat snapshot hardlink ditolak; isinya tidak diubah.
    let dir = temp_dir("muat-hardlink");
    let luar = temp_dir("muat-hardlink-luar");
    {
        let (mut store, _) = PersistStore::open(&dir, StoreKind::Learn).unwrap();
        store.put("kunci", "nilai", 1).unwrap();
        store.save().unwrap();
    }
    let salinan = luar.join("salinan.semar");
    std::fs::hard_link(dir.join("learn.semar"), &salinan).unwrap();
    let sebelum = std::fs::read(&salinan).unwrap();
    assert!(
        PersistStore::open(&dir, StoreKind::Learn).is_err(),
        "snapshot hardlink harus ditolak"
    );
    assert_eq!(std::fs::read(&salinan).unwrap(), sebelum);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&luar).ok();

    // Muat snapshot symlink ditolak; target utuh.
    let dir = temp_dir("muat-symlink");
    let luar = temp_dir("muat-symlink-luar");
    let target = luar.join("asli.semar");
    {
        let (mut store, _) = PersistStore::open(&luar, StoreKind::Learn).unwrap();
        store.put("kunci", "nilai", 1).unwrap();
        store.save().unwrap();
        std::fs::rename(luar.join("learn.semar"), &target).unwrap();
    }
    symlink(&target, dir.join("learn.semar")).unwrap();
    let sebelum = std::fs::read(&target).unwrap();
    assert!(PersistStore::open(&dir, StoreKind::Learn).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), sebelum);
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(luar).ok();
}

// ---------------------------------------------------------- butir 5

fn tulis_skill_snapshot(dir: &Path, nama: &str, sukses: u32, gagal: u32, langkah: &str) {
    let (mut store, _) = PersistStore::open(dir, StoreKind::Learn).unwrap();
    let hash = semar::sha256::sha256_hex(nama.as_bytes());
    store
        .put(
            &format!("skill:{hash}"),
            &format!("{nama}\t{sukses}\t{gagal}\t0\t0\t-\t1"),
            0,
        )
        .unwrap();
    store
        .put(&format!("skill-step:{hash}:00"), langkah, 0)
        .unwrap();
    store.save().unwrap();
}

#[test]
fn wave_15digit_non_luhn_tidak_merusak_restore() {
    let dir = temp_dir("wave-15digit");
    tulis_skill_snapshot(
        &dir,
        "cek pesanan slotangka",
        1,
        0,
        "cek pesanan 123456789012345",
    );
    let wave = WaveState::with_persist_dir(&dir);
    assert!(wave.persist_active(), "{}", wave.persist_status());
    let view = wave.belajar_view(100);
    assert_eq!(view.contoh.len(), 1, "skill hilang saat restore");
    assert!(
        view.contoh[0].langkah[0].contains("123456789012345"),
        "nomor pesanan teredaksi: {:?}",
        view.contoh[0].langkah
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn wave_skill_konstanta_app_angka_simpan_pulihkan() {
    let dir = temp_dir("wave-konstanta");
    {
        let mut wave = WaveState::with_persist_dir(&dir);
        assert!(wave.persist_active(), "{}", wave.persist_status());
        // Tujuan tanpa slot; langkah memuat app+angka konstanta.
        let tersimpan = wave.distilasi_guru(
            "siapkan kerja",
            &[
                "buka chrome".to_string(),
                "atur volume ke 50 persen".to_string(),
            ],
            &apps(),
            100,
        );
        assert!(tersimpan);
        let view = wave.belajar_view(200);
        assert_eq!(view.contoh.len(), 1);
        assert_eq!(view.contoh[0].app_asal.as_deref(), Some("chrome"));
        assert_eq!(view.contoh[0].angka_asal.as_deref(), Some("50"));
        let isi = isi_slot(&view.contoh[0], "siapkan kerja", &apps())
            .expect("konstanta harus bisa mengisi slot");
        assert_eq!(isi, vec!["buka chrome", "atur volume ke 50 persen"]);
    }
    // Sesudah restart konstanta asli pulih dari disk.
    let wave = WaveState::with_persist_dir(&dir);
    assert!(wave.persist_active(), "{}", wave.persist_status());
    let view = wave.belajar_view(300);
    assert_eq!(view.contoh.len(), 1, "skill tidak pulih");
    assert_eq!(view.contoh[0].app_asal.as_deref(), Some("chrome"));
    assert_eq!(view.contoh[0].angka_asal.as_deref(), Some("50"));
    let isi = isi_slot(&view.contoh[0], "siapkan kerja", &apps())
        .expect("konstanta pulih harus bisa mengisi slot");
    assert_eq!(isi, vec!["buka chrome", "atur volume ke 50 persen"]);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn wave_skill_gagal_melebihi_sukses_dikecualikan() {
    let dir = temp_dir("wave-gagal");
    tulis_skill_snapshot(&dir, "skill buruk", 1, 2, "buka chrome");
    // Skill kedua ditulis ke toko yang sama lewat snapshot baru:
    // gabung manual dengan membuka ulang toko learn.
    {
        let (mut store, _) = PersistStore::open(&dir, StoreKind::Learn).unwrap();
        let nama = "skill baik";
        let hash = semar::sha256::sha256_hex(nama.as_bytes());
        store
            .put(
                &format!("skill:{hash}"),
                &format!("{nama}\t2\t2\t0\t0\t-\t1"),
                0,
            )
            .unwrap();
        store
            .put(&format!("skill-step:{hash}:00"), "buka firefox", 0)
            .unwrap();
        store.save().unwrap();
    }
    let wave = WaveState::with_persist_dir(&dir);
    assert!(wave.persist_active(), "{}", wave.persist_status());
    let view = wave.belajar_view(100);
    let nama: Vec<&str> = view.contoh.iter().map(|c| c.nama_skill.as_str()).collect();
    assert_eq!(
        nama,
        vec!["skill baik"],
        "skill gagal>sukses harus dikecualikan"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn simpan_ajaran_bool_dan_engine_jujur() {
    let mut wave = WaveState::new();
    assert!(wave.simpan_ajaran("gaspol", "besarkan volume", 100));
    assert!(
        !wave.simpan_ajaran("kunci", "password rahasiaku123", 101),
        "ajaran berrahasia harus ditolak"
    );

    struct Diam;
    impl Launcher for Diam {
        fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let dir = temp_dir("engine-ajaran");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(Diam),
    )
    .unwrap();
    let out = engine.handle_command("kalau kubilang gaspol maksudnya password rahasiaku123");
    assert!(
        !out.message.contains("Sudah saya ingat"),
        "engine mengaku ingat padahal ditolak: {}",
        out.message
    );
    assert!(
        out.message.contains("tidak saya simpan"),
        "engine harus jujur ditolak: {}",
        out.message
    );
    assert!(
        !out.message.contains("rahasiaku123"),
        "rahasia diulang ke jawaban: {}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn wave_persist_dir_diganti_folder_lain_terdeteksi() {
    let induk = temp_dir("wave-devino");
    let dir = induk.join("persist");
    let mut wave = WaveState::with_persist_dir(&dir);
    assert!(wave.persist_active(), "{}", wave.persist_status());
    wave.mirror_memory("kota", "semarang", 100);
    assert!(dir.join("learn.semar").exists());
    // Folder lama di-rename, folder baru dibuat di path sama.
    std::fs::rename(&dir, induk.join("persist-lama")).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    wave.mirror_memory("kota", "jakarta", 200);
    assert!(
        !wave.persist_active(),
        "folder pengganti harus terdeteksi lewat dev+ino"
    );
    assert!(
        !dir.join("learn.semar").exists(),
        "tidak boleh menulis ke folder pengganti"
    );
    std::fs::remove_dir_all(induk).ok();
}

// ---------------------------------------------------------- butir 9

#[test]
fn temporal_deserialize_anti_underflow_dan_batas() {
    // Baris checksum menelan seluruh data: dulu underflow.
    assert!(TemporalMemory::deserialize("C\tabc").is_err());
    assert!(TemporalMemory::deserialize("C\tabc\n").is_err());
    assert!(TemporalMemory::deserialize("").is_err());
    // Batas 2MB.
    let besar = "x".repeat(2 * 1024 * 1024 + 1);
    assert!(TemporalMemory::deserialize(&besar).is_err());
    // Batas jumlah fakta.
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(1, "ketik", "uji");
    for i in 0..8193 {
        mem.assert_fact(
            &format!("subjek{i}"),
            "predikat",
            "nilai",
            "",
            1,
            1,
            ep,
            ProfileKind::General,
            None,
        );
    }
    assert!(TemporalMemory::deserialize(&mem.serialize()).is_err());
    // Batas jumlah episode.
    let mut mem = TemporalMemory::new();
    for _ in 0..8193 {
        mem.add_episode(1, "ketik", "uji");
    }
    assert!(TemporalMemory::deserialize(&mem.serialize()).is_err());
}

#[test]
fn temporal_bi_temporal_koreksi_retroaktif_dan_format_lama() {
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(0, "ketik", "catatan");
    mem.assert_fact(
        "bos",
        "kota",
        "semarang",
        "bos kota semarang",
        0,
        0,
        ep,
        ProfileKind::General,
        None,
    );
    // Koreksi retroaktif: berlaku sejak 5, baru dicatat pada 100.
    mem.assert_fact(
        "bos",
        "kota",
        "jakarta",
        "bos kota jakarta",
        5,
        100,
        ep,
        ProfileKind::General,
        None,
    );
    let nilai = |m: &TemporalMemory, valid: i64, known: Option<i64>| {
        m.query_as_of("bos", "kota", valid, known)
            .map(|f| f.value.clone())
    };
    // Sebelum koreksi diketahui, jawaban lama yang benar.
    assert_eq!(nilai(&mem, 7, Some(50)).as_deref(), Some("semarang"));
    // Sesudah koreksi diketahui, nilai baru untuk waktu >= 5.
    assert_eq!(nilai(&mem, 7, Some(150)).as_deref(), Some("jakarta"));
    // Sebelum koreksi berlaku, nilai lama tetap benar.
    assert_eq!(nilai(&mem, 3, Some(150)).as_deref(), Some("semarang"));
    assert_eq!(nilai(&mem, 3, Some(50)).as_deref(), Some("semarang"));
    assert_eq!(
        mem.current("bos", "kota", 7).map(|f| f.value.as_str()),
        Some("jakarta")
    );
    let lama = mem.history("bos", "kota")[0];
    assert_eq!(lama.invalidated_at, Some(100));
    assert_eq!(lama.valid_to, Some(5));

    // Roundtrip format kini mempertahankan invalidated_at.
    let pulih = TemporalMemory::deserialize(&mem.serialize()).unwrap();
    assert_eq!(nilai(&pulih, 7, Some(50)).as_deref(), Some("semarang"));
    assert_eq!(nilai(&pulih, 7, Some(150)).as_deref(), Some("jakarta"));

    // Berkas lama tanpa field invalidated_at (13 field) tetap
    // dimuat dan query bi-temporalnya tetap benar.
    let mut badan = String::new();
    for line in mem.serialize().lines() {
        if line.starts_with("C\t") {
            continue;
        }
        if line.starts_with("F\t") {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 14);
            badan.push_str(&fields[..13].join("\t"));
        } else {
            badan.push_str(line);
        }
        badan.push('\n');
    }
    let lama_teks = format!("{badan}C\t{:016x}\n", fnv1a(badan.as_bytes()));
    let pulih_lama = TemporalMemory::deserialize(&lama_teks).unwrap();
    assert_eq!(nilai(&pulih_lama, 7, Some(50)).as_deref(), Some("semarang"));
    assert_eq!(nilai(&pulih_lama, 7, Some(150)).as_deref(), Some("jakarta"));
    assert_eq!(
        nilai(&pulih_lama, 3, Some(150)).as_deref(),
        Some("semarang")
    );
}

// --------------------------------------------------------- butir 10

#[test]
fn sandbox_catatan_append_last_remove_dan_batas() {
    let dir = temp_dir("sandbox-catatan");
    let sandbox = Sandbox::open(&dir).unwrap();
    let rel = Path::new("catatan.txt");
    sandbox.append_line(rel, "baris satu").unwrap();
    sandbox.append_line(rel, "baris dua").unwrap();
    assert_eq!(
        sandbox.last_line(rel).unwrap().as_deref(),
        Some("baris dua")
    );
    sandbox.remove_last_line(rel, "baris dua").unwrap();
    assert_eq!(
        sandbox.last_line(rel).unwrap().as_deref(),
        Some("baris satu")
    );
    // Tidak ada sisa berkas sementara undo.
    let sisa: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp"))
        .collect();
    assert!(sisa.is_empty(), "sisa tmp: {sisa:?}");

    // Berkas catatan melewati batas total ditolak append/undo.
    let besar = dir.join("besar.txt");
    std::fs::write(&besar, vec![b'x'; (Sandbox::MAX_NOTE_BYTES + 1) as usize]).unwrap();
    assert!(sandbox.append_line(Path::new("besar.txt"), "lagi").is_err());
    assert!(sandbox
        .remove_last_line(Path::new("besar.txt"), "x")
        .is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn sandbox_catatan_symlink_dan_fifo_ditolak_tanpa_menggantung() {
    use std::os::unix::fs::symlink;
    let dir = temp_dir("sandbox-tautan");
    let luar = temp_dir("sandbox-tautan-luar");
    let target = luar.join("penting.txt");
    std::fs::write(&target, "UTUH\n").unwrap();
    symlink(&target, dir.join("catatan.txt")).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    assert!(sandbox
        .append_line(Path::new("catatan.txt"), "serangan")
        .is_err());
    assert!(sandbox.last_line(Path::new("catatan.txt")).is_err());
    assert!(sandbox
        .remove_last_line(Path::new("catatan.txt"), "UTUH")
        .is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "UTUH\n");

    // FIFO: append tidak boleh menggantung (NONBLOCK).
    let fifo = dir.join("pipa.txt");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(sandbox.append_line(Path::new("pipa.txt"), "halo").is_err());
    assert!(sandbox.last_line(Path::new("pipa.txt")).is_err());
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(luar).ok();
}

#[test]
fn alias_simpan_muat_roundtrip() {
    let dir = temp_dir("alias");
    let path = dir.join("alias.txt");
    let mut map = BTreeMap::new();
    map.insert("kerjaan".to_string(), "buka firefox".to_string());
    save_aliases(&path, &map).unwrap();
    assert_eq!(load_aliases(&path).unwrap(), map);
    // Simpan ulang menimpa bersih.
    map.insert("istirahat".to_string(), "volume turun".to_string());
    save_aliases(&path, &map).unwrap();
    assert_eq!(load_aliases(&path).unwrap(), map);
    std::fs::remove_dir_all(dir).ok();
}
