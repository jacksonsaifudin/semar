//! Regresi keamanan memori: redaksi idempoten dan pasti, label
//! rahasia kunci+nilai, batas sesudah redaksi, jam mundur, TTL
//! eksplisit, niat memori tidak ke bridge, pemulihan berkas.

use std::collections::BTreeMap;
use std::path::PathBuf;

use semar::engine::{Engine, Launcher};
use semar::memory::{
    normalize_key, parse_memory_command, validate_value, MemoryAction, MemoryKind, MemoryLayer,
    MemoryStore, MEMORY_FILE, MEMORY_MARKER_FILE,
};
use semar::routing::redact_sensitive;
use semar::sandbox::Sandbox;

const NOW: u64 = 1_700_000_000;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-memori-audit-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &std::path::Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap()
}

#[test]
fn redaksi_idempoten_corpus() {
    for text in [
        "reset password akun email besok",
        "password adalah hunter2",
        "token={abc}",
        "sandi (abc)",
        "password=hunter2",
        "password: hunter2",
        "sandi wifi adalah rahasia123",
        "token: abcdefghijklmnop",
        "pin 987654",
        "otp 123456",
        "secret key xyzsecretvalue",
        "Bearer abcdefghijklmnop",
        "authorization: Bearer abcdefghijklmnop",
        "api_key=contoh12345",
        "kata sandi adalah abc123",
        "seed phrase: alpha bravo charlie",
        "kartu 4111 1111 1111 1111 selesai",
        "cookie: session=abc123; mode=aman",
        "password \"hunter2\"",
        "password=[direduksi]",
        "password [direduksi]",
        "password adalah [direduksi]",
        "token={[direduksi]}",
        "sandi ([direduksi])",
        "reset password akun [direduksi] besok",
        "password <redacted>",
        "judul password=hunter2 selesai",
        "mode aman",
        "cara reset password",
        "token-based auth dibahas",
    ] {
        let once = redact_sensitive(text);
        let twice = redact_sensitive(&once);
        assert_eq!(
            once, twice,
            "tidak idempoten: {text:?} -> {once:?} -> {twice:?}"
        );
    }
}

#[test]
fn simpan_muat_ulang_tidak_merusak_memori() {
    for (index, value) in [
        "reset password akun email besok",
        "password adalah hunter2",
        "token={abc}",
        "sandi (abc)",
    ]
    .iter()
    .enumerate()
    {
        let dir = temp_dir(&format!("muat-ulang-{index}"));
        {
            let mut store = MemoryStore::load(&dir);
            store
                .remember(
                    NOW,
                    MemoryLayer::Fact,
                    MemoryKind::Text,
                    "kota",
                    "Semarang",
                    None,
                )
                .unwrap();
            let outcome = store
                .remember(
                    NOW,
                    MemoryLayer::Fact,
                    MemoryKind::Text,
                    &format!("catatan {index}"),
                    value,
                    None,
                )
                .unwrap();
            assert!(outcome.redacted, "{value} -> {}", outcome.entry.value);
            for secret in ["hunter2", "abc"] {
                if value.contains(secret) && *value != "reset password akun email besok" {
                    assert!(
                        !outcome.entry.value.contains(secret),
                        "{}",
                        outcome.entry.value
                    );
                }
            }
        }
        let mut reloaded = MemoryStore::load(&dir);
        assert!(
            !reloaded.is_broken(),
            "muat ulang rusak untuk {value:?}: {:?}",
            reloaded.broken_reason()
        );
        assert_eq!(
            reloaded.recall(NOW, None, "kota").unwrap().unwrap().value,
            "Semarang"
        );
        assert!(reloaded
            .recall(NOW, None, &format!("catatan {index}"))
            .unwrap()
            .is_some());
    }
}

#[test]
fn rahasia_sesudah_kata_antara_ditolak_utuh() {
    for value in [
        "password saya hunter9",
        "sandi wifi rumah BOCOR999",
        "pin atm bca 123456",
        "password adalah hunter9 besok",
        "password [direduksi] hunter9",
    ] {
        let result = validate_value(MemoryKind::Text, value);
        assert!(result.is_err(), "wajib ditolak utuh: {value} -> {result:?}");
    }
    // Bentuk pasti tetap boleh tersimpan teredaksi.
    for value in [
        "password=hunter9",
        "password adalah hunter9",
        "sandi wifi adalah rahasia123",
        "pin 987654",
        "reset password akun email besok",
        "auth server abc123",
        "kode verifikasi bank 123456",
    ] {
        let (stored, redacted) = validate_value(MemoryKind::Text, value)
            .unwrap_or_else(|e| panic!("bentuk pasti ditolak: {value}: {e}"));
        assert!(redacted, "{value} -> {stored}");
        assert!(!stored.contains("hunter9"), "{stored}");
        assert!(!stored.contains("rahasia123"), "{stored}");
    }
}

#[test]
fn label_rahasia_di_kunci_ditolak() {
    for key in [
        "kata kunci wifi",
        "pass wifi",
        "passcode hp",
        "pasword email",
        "auth server",
        "authorization api",
        "bearer api",
        "kode verifikasi bank",
        "kata kunci",
        "pass",
        "auth",
        "kunci wifi",
        "kode otp",
    ] {
        assert!(normalize_key(key).is_err(), "kunci wajib ditolak: {key}");
        let mut store = MemoryStore::in_memory();
        assert!(
            store
                .remember(NOW, MemoryLayer::Fact, MemoryKind::Text, key, "nilai", None)
                .is_err(),
            "simpan wajib ditolak: {key}"
        );
    }
    for key in [
        "pintu rumah",
        "pinjaman buku",
        "kata kunci pelajaran",
        "kunci rumah",
        "kode pos",
    ] {
        assert!(normalize_key(key).is_ok(), "kunci wajar wajib sah: {key}");
    }
}

#[test]
fn label_rahasia_di_nilai_tidak_lolos_mentah() {
    for (value, secret) in [
        ("kata kunci wifi adalah abc12345", "abc12345"),
        ("pass wifi abc12345", "abc12345"),
        ("passcode hp 123456", "123456"),
        ("pasword email abc12345", "abc12345"),
        ("authorization api abc12345", "abc12345"),
        ("bearer api abc12345", "abc12345"),
    ] {
        if let Ok((stored, redacted)) = validate_value(MemoryKind::Text, value) {
            assert!(redacted, "{value} -> {stored}");
            assert!(!stored.contains(secret), "{value} -> {stored}");
        }
    }
}

#[test]
fn batas_nilai_dinilai_sesudah_redaksi() {
    // 510 byte sebelum redaksi, jauh di atas 512 sesudahnya.
    let many = "password=x ".repeat(42);
    let many = many.trim();
    assert!(many.len() <= 512, "{}", many.len());
    assert!(
        validate_value(MemoryKind::Text, many).is_err(),
        "hasil redaksi melebihi batas wajib ditolak"
    );
}

#[test]
fn jam_mundur_simpan_ubah_tidak_merusak() {
    let dir = temp_dir("jam-mundur");
    {
        let mut store = MemoryStore::load(&dir);
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "kota",
                "Semarang",
                None,
            )
            .unwrap();
        store
            .update(NOW - 2, None, "kota", "Ungaran", None)
            .unwrap();
    }
    let mut reloaded = MemoryStore::load(&dir);
    assert!(!reloaded.is_broken(), "{:?}", reloaded.broken_reason());
    assert_eq!(
        reloaded.recall(NOW, None, "kota").unwrap().unwrap().value,
        "Ungaran"
    );
}

#[test]
fn ttl_hanya_sintaks_eksplisit_bukan_jadwal() {
    match parse_memory_command("ingat jadwal obat adalah tiap pagi selama 2 jam") {
        Some(Ok(MemoryAction::Remember {
            value, ttl_secs, ..
        })) => {
            assert_eq!(ttl_secs, None, "jadwal tidak boleh jadi TTL");
            assert_eq!(value, "tiap pagi selama 2 jam");
        }
        other => panic!("bentuk jadwal salah: {other:?}"),
    }
    match parse_memory_command("ingat fokus adalah rapat selama 2 jam") {
        Some(Ok(MemoryAction::Remember {
            value, ttl_secs, ..
        })) => {
            assert_eq!(ttl_secs, Some(7200));
            assert_eq!(value, "rapat");
        }
        other => panic!("TTL eksplisit hilang: {other:?}"),
    }
    match parse_memory_command("ingat jadwal obat adalah tiap pagi, kedaluwarsa dalam 2 jam") {
        Some(Ok(MemoryAction::Remember {
            value, ttl_secs, ..
        })) => {
            assert_eq!(ttl_secs, Some(7200));
            assert_eq!(value, "tiap pagi");
        }
        other => panic!("TTL kedaluwarsa-dalam salah: {other:?}"),
    }
}

#[test]
fn niat_memori_salah_bentuk_tidak_ditawarkan_bridge() {
    let dir = temp_dir("niat-memori");
    let engine = engine_in(&dir);
    for command in [
        "tolong ingat alergi saya adalah udang",
        "tolong simpan alergi saya udang",
        "ingat alergi saya udang",
        "please remember my allergy is shrimp",
    ] {
        let out = engine.handle_command(command);
        if let Some(miss) = &out.miss {
            assert!(
                !miss.offer_bridge,
                "niat memori ditawarkan bridge: {command}"
            );
        }
        assert!(
            !out.message.contains("bisa diteruskan ke guru kepintaran"),
            "{command}: {}",
            out.message
        );
    }
}

#[test]
fn karantina_entri_rusak_entri_sehat_tetap_hidup() {
    let dir = temp_dir("karantina");
    {
        let mut store = MemoryStore::load(&dir);
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "kota",
                "Semarang",
                None,
            )
            .unwrap();
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "warna",
                "biru",
                None,
            )
            .unwrap();
    }
    // Sunting satu entri jadi tidak sah, perbaiki hash penanda
    // supaya snapshot utuh tetapi entri itu melanggar kebijakan.
    let text = std::fs::read_to_string(dir.join(MEMORY_FILE)).unwrap();
    let edited = text.replace("\tbiru\t", "\tpassword saya hunter9\t");
    assert_ne!(text, edited);
    let generation = text
        .lines()
        .next()
        .unwrap()
        .strip_prefix("semar-memori-v1 generation=")
        .unwrap()
        .trim()
        .to_string();
    std::fs::write(dir.join(MEMORY_FILE), &edited).unwrap();
    std::fs::write(
        dir.join(MEMORY_MARKER_FILE),
        format!(
            "{generation} {}\n",
            semar::sha256::sha256_hex(edited.as_bytes())
        ),
    )
    .unwrap();
    let mut store = MemoryStore::load(&dir);
    assert!(
        !store.is_broken(),
        "karantina bukan rusak total: {:?}",
        store.broken_reason()
    );
    assert_eq!(
        store.recall(NOW, None, "kota").unwrap().unwrap().value,
        "Semarang"
    );
    assert!(store.recall(NOW, None, "warna").unwrap().is_none());
    assert_eq!(store.quarantined_count(), 1);
    // Perbaiki menulis ulang tanpa entri karantina.
    assert_eq!(store.repair(NOW).unwrap(), 1);
    let mut reloaded = MemoryStore::load(&dir);
    assert!(!reloaded.is_broken());
    assert_eq!(reloaded.quarantined_count(), 0);
    assert_eq!(
        reloaded.recall(NOW, None, "kota").unwrap().unwrap().value,
        "Semarang"
    );
}

#[cfg(unix)]
#[test]
fn hapus_semua_memulihkan_symlink_hardlink_fifo() {
    for kind in ["symlink", "hardlink", "fifo"] {
        let dir = temp_dir(&format!("pulih-{kind}"));
        {
            let mut store = MemoryStore::load(&dir);
            store
                .remember(
                    NOW,
                    MemoryLayer::Fact,
                    MemoryKind::Text,
                    "kota",
                    "Semarang",
                    None,
                )
                .unwrap();
        }
        let target = dir.join("target-luar.txt");
        std::fs::write(&target, "jangan disentuh").unwrap();
        std::fs::remove_file(dir.join(MEMORY_FILE)).unwrap();
        match kind {
            "symlink" => std::os::unix::fs::symlink(&target, dir.join(MEMORY_FILE)).unwrap(),
            "hardlink" => std::fs::hard_link(&target, dir.join(MEMORY_FILE)).unwrap(),
            _ => {
                let status = std::process::Command::new("mkfifo")
                    .arg(dir.join(MEMORY_FILE))
                    .status()
                    .unwrap();
                assert!(status.success());
            }
        }
        let mut store = MemoryStore::load(&dir);
        assert!(store.is_broken(), "{kind} wajib ditolak saat muat");
        store
            .wipe(NOW)
            .unwrap_or_else(|e| panic!("hapus semua wajib memulihkan {kind}: {e}"));
        assert!(!store.is_broken());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "jangan disentuh");
        let reloaded = MemoryStore::load(&dir);
        assert!(
            !reloaded.is_broken(),
            "{kind}: {:?}",
            reloaded.broken_reason()
        );
    }
}

#[test]
fn alias_nilai_kata_kendali_ditolak() {
    for value in [
        "setujui", "batalkan", "berhenti", "ya", "tidak", "stop", "cancel", "approve",
    ] {
        assert!(
            validate_value(MemoryKind::AppAlias, value).is_err(),
            "alias aplikasi kata kendali wajib ditolak: {value}"
        );
        assert!(
            validate_value(MemoryKind::FolderAlias, value).is_err(),
            "alias folder kata kendali wajib ditolak: {value}"
        );
    }
    assert!(validate_value(MemoryKind::AppAlias, "firefox").is_ok());
}

#[test]
fn kunci_unicode_batas_sesudah_normalisasi() {
    // 32 karakter 'İ' = 64 byte; lowercase jadi 'i̇' 3 byte
    // per karakter = 96 byte, melebihi batas kunci 64.
    let key = "İ".repeat(32);
    assert_eq!(key.len(), 64);
    assert!(normalize_key(&key).is_err());
    let dir = temp_dir("kunci-unicode");
    let mut store = MemoryStore::load(&dir);
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            &key,
            "nilai",
            None
        )
        .is_err());
    assert!(!MemoryStore::load(&dir).is_broken());
}

#[test]
fn rollback_berpasangan_terdeteksi_jangkar_audit() {
    let dir = temp_dir("rollback-audit");
    let (old_file, old_marker);
    {
        let mut store = MemoryStore::load(&dir);
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "kota",
                "Semarang",
                None,
            )
            .unwrap();
        old_file = std::fs::read(dir.join(MEMORY_FILE)).unwrap();
        old_marker = std::fs::read(dir.join(MEMORY_MARKER_FILE)).unwrap();
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "warna",
                "biru",
                None,
            )
            .unwrap();
        // Audit mengakui generasi terbaru, seperti mesin.
        std::fs::write(
            dir.join(".semar-audit.log"),
            format!(
                "{NOW} event=memory detail=\"kind=memory_remember generation={}\"\n",
                store.generation()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                dir.join(".semar-audit.log"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
        }
    }
    // Pasangan lama konsisten diganti utuh: tanpa audit lolos,
    // dengan jangkar audit terdeteksi rollback.
    std::fs::write(dir.join(MEMORY_FILE), &old_file).unwrap();
    std::fs::write(dir.join(MEMORY_MARKER_FILE), &old_marker).unwrap();
    let store = MemoryStore::load(&dir);
    assert!(store.is_broken(), "rollback berpasangan wajib terdeteksi");
    assert!(
        store.broken_reason().unwrap_or("").contains("rollback"),
        "{:?}",
        store.broken_reason()
    );
}

#[test]
fn tulis_terputus_penanda_maju_pulih_dengan_bukti_audit() {
    let dir = temp_dir("tulis-terputus");
    let generation;
    {
        let mut store = MemoryStore::load(&dir);
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "kota",
                "Semarang",
                None,
            )
            .unwrap();
        generation = store.generation();
        std::fs::write(
            dir.join(".semar-audit.log"),
            format!("{NOW} event=memory detail=\"kind=memory_remember generation={generation}\"\n"),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                dir.join(".semar-audit.log"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
        }
    }
    // Crash sesudah penanda generasi berikutnya, sebelum berkas.
    std::fs::write(
        dir.join(MEMORY_MARKER_FILE),
        format!("{} {}\n", generation + 1, "a".repeat(64)),
    )
    .unwrap();
    let mut store = MemoryStore::load(&dir);
    assert!(
        !store.is_broken(),
        "wajib pulih: {:?}",
        store.broken_reason()
    );
    assert!(store.recovered_note().is_some());
    assert_eq!(
        store.recall(NOW, None, "kota").unwrap().unwrap().value,
        "Semarang"
    );
    // Simpan berikutnya jalan lagi, tidak terkunci.
    store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "warna",
            "biru",
            None,
        )
        .unwrap();
    assert!(!MemoryStore::load(&dir).is_broken());
}

#[test]
fn gabungan_kunci_nilai_mirip_rahasia_ditolak() {
    let mut store = MemoryStore::in_memory();
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "wifi rumah",
            "abc12345",
            None
        )
        .is_err());
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "wifi rumah",
            "cepat",
            None
        )
        .is_ok());
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "email saya",
            "bos@example.com",
            None
        )
        .is_ok());
}

#[test]
fn perintah_perbaiki_memori_terparse() {
    assert_eq!(
        parse_memory_command("perbaiki memori"),
        Some(Ok(MemoryAction::Repair))
    );
    assert_eq!(
        parse_memory_command("tolong perbaiki memori"),
        Some(Ok(MemoryAction::Repair))
    );
}

#[cfg(unix)]
#[test]
fn pin_folder_buat_ulang_terdeteksi_berulang() {
    use semar::catalog::validate_allow_dir;
    for round in 0..10 {
        let dir = temp_dir(&format!("pin-ulang-{round}"));
        let allow = validate_allow_dir("unduhan", &dir).unwrap();
        assert!(allow.check_pin().is_ok());
        // Isi berubah: pin tetap sah.
        std::fs::write(dir.join("berkas.txt"), "isi").unwrap();
        assert!(allow.check_pin().is_ok(), "isi berubah bukan ganti folder");
        std::fs::remove_file(dir.join("berkas.txt")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        assert!(
            allow.check_pin().is_err(),
            "folder buat-ulang wajib terdeteksi putaran {round}"
        );
    }
}

#[test]
fn penanda_redaksi_literal_dari_pengguna_ditolak() {
    let mut store = MemoryStore::in_memory();
    for value in [
        "Hunter9! [direduksi]",
        "superSecret42 <redacted>",
        "password [direduksi]",
    ] {
        assert!(
            store
                .remember(
                    NOW,
                    MemoryLayer::Fact,
                    MemoryKind::Text,
                    "catatan",
                    value,
                    None
                )
                .is_err(),
            "penanda literal wajib ditolak: {value}"
        );
    }
    // Nilai teredaksi hasil mesin tetap tersimpan dan termuat.
    let dir = temp_dir("penanda-mesin");
    {
        let mut store = MemoryStore::load(&dir);
        store
            .remember(
                NOW,
                MemoryLayer::Fact,
                MemoryKind::Text,
                "catatan",
                "password adalah hunter9",
                None,
            )
            .unwrap();
    }
    assert!(!MemoryStore::load(&dir).is_broken());
}

#[test]
fn gabungan_kunci_nilai_tanda_baca_ditolak() {
    let mut store = MemoryStore::in_memory();
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "wifi",
            "Hunter9!",
            None
        )
        .is_err());
}

#[test]
fn sinonim_niat_memori_tidak_ditawarkan_bridge() {
    let dir = temp_dir("sinonim-niat");
    let engine = engine_in(&dir);
    for command in ["catat alergi saya: udang", "rekam alergi saya udang"] {
        let out = engine.handle_command(command);
        if let Some(miss) = &out.miss {
            assert!(
                !miss.offer_bridge,
                "sinonim niat memori ditawarkan: {command}"
            );
        }
        assert!(
            !out.message.contains("bisa diteruskan ke guru kepintaran"),
            "{command}: {}",
            out.message
        );
    }
}
