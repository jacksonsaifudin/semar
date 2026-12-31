//! Regresi dobel-redaksi memori: parser koreksi tidak boleh
//! pra-meredaksi nilai lalu ditolak `remember` karena penanda
//! hasil redaksinya sendiri. Nilai aksi tetap mentah, redaksi
//! hanya satu pintu di `MemoryStore::remember`/`update`, kunci
//! turunan berasal dari teks teredaksi tanpa token penanda atau
//! label rahasia, dan tampilan aksi tidak membocorkan rahasia.

use std::path::PathBuf;

use semar::memory::{
    normalize_key, parse_memory_command, MemoryAction, MemoryKind, MemoryLayer, MemoryStore,
    MEMORY_FILE,
};

const NOW: u64 = 1_700_000_000;
const TOKEN_SECRET: &str = "abc123";
const SK_SECRET: &str = "sk-1234567890abcdef";

fn parse_remember(input: &str) -> (MemoryLayer, MemoryKind, String, String) {
    match parse_memory_command(input) {
        Some(Ok(MemoryAction::Remember {
            layer,
            kind,
            key,
            value,
            ..
        })) => (layer, kind, key, value),
        other => panic!("wajib Remember untuk {input:?}: {other:?}"),
    }
}

fn parse_action(input: &str) -> MemoryAction {
    match parse_memory_command(input) {
        Some(Ok(action)) => action,
        other => panic!("wajib aksi memori untuk {input:?}: {other:?}"),
    }
}

fn simpan(input: &str) -> semar::memory::RememberOutcome {
    let (layer, kind, key, value) = parse_remember(input);
    let mut store = MemoryStore::in_memory();
    store
        .remember(NOW, layer, kind, &key, &value, None)
        .unwrap_or_else(|e| panic!("simpan {input:?} wajib lolos: {e}"))
}

fn assert_tanpa_rahasia(teks: &str, rahasia: &[&str], konteks: &str) {
    for secret in rahasia {
        assert!(
            !teks.contains(secret),
            "{konteks} membocorkan {secret:?}: {teks:?}"
        );
    }
}

fn assert_kunci_fallback(kunci: &str, awalan: &str) {
    let hash = kunci
        .strip_prefix(&format!("{awalan} teredaksi "))
        .unwrap_or_else(|| panic!("kunci wajib fallback generik ber-hash: {kunci:?}"));
    assert_eq!(hash.len(), 16, "hash fallback 16 heks: {kunci:?}");
    assert!(
        hash.chars().all(|c| c.is_ascii_hexdigit()),
        "hash fallback wajib heks: {kunci:?}"
    );
    assert_eq!(
        normalize_key(kunci).unwrap(),
        kunci,
        "kunci fallback wajib sah menurut normalize_key"
    );
}

#[test]
fn koreksi_token_di_akhir_tersimpan_teredaksi_satu_pintu() {
    let input = "koreksi: buka Chrome dulu sebelum Gmail token=abc123";
    let action = parse_action(input);
    let (layer, kind, key, value) = parse_remember(input);
    // Parser tidak pra-meredaksi: nilai aksi mentah persis,
    // tanpa penanda yang akan ditolak remember sebagai palsu.
    assert_eq!(value, "buka Chrome dulu sebelum Gmail token=abc123");
    assert!(!value.contains("[direduksi]"), "{value}");
    assert_eq!(key, "aturan buka chrome dulu sebelum");
    assert_tanpa_rahasia(&action.display_exact(), &[TOKEN_SECRET], "display_exact");
    // canonical_fields tetap mentah: hanya dipakai sidik hash
    // pengikat persetujuan, bukan tampilan.
    assert!(
        action.canonical_fields().iter().any(|f| f == &value),
        "canonical wajib memuat nilai mentah persis: {:?}",
        action.canonical_fields()
    );

    let mut store = MemoryStore::in_memory();
    let outcome = store
        .remember(NOW, layer, kind, &key, &value, None)
        .expect("remember tidak boleh menolak hasil parser koreksi");
    assert!(outcome.redacted, "{}", outcome.entry.value);
    assert_eq!(outcome.entry.key, key);
    assert!(
        outcome.entry.value.contains("Chrome"),
        "{}",
        outcome.entry.value
    );
    assert!(
        outcome.entry.value.contains("Gmail"),
        "{}",
        outcome.entry.value
    );
    assert!(
        outcome.entry.value.contains("[direduksi]") || outcome.entry.value.contains("<redacted>"),
        "nilai tersimpan wajib berpenanda redaksi: {}",
        outcome.entry.value
    );
    assert_tanpa_rahasia(&outcome.entry.value, &[TOKEN_SECRET], "nilai tersimpan");
    assert_tanpa_rahasia(&outcome.entry.key, &[TOKEN_SECRET], "kunci tersimpan");
    assert_tanpa_rahasia(
        &outcome.entry.display_line(NOW),
        &[TOKEN_SECRET],
        "display tersimpan",
    );
    let recalled = store.recall(NOW, None, &key).unwrap().unwrap();
    assert_eq!(recalled.value, outcome.entry.value);
}

#[test]
fn koreksi_jangan_pakai_token_fallback_hash_dari_teredaksi() {
    let input = "koreksi: jangan pakai token=abc123";
    let action = parse_action(input);
    let (_, _, key, value) = parse_remember(input);
    assert_eq!(
        value, "token=abc123",
        "nilai aksi mentah, bukan pra-redaksi"
    );
    assert_kunci_fallback(&key, "larangan");
    assert_tanpa_rahasia(&key, &[TOKEN_SECRET, "token"], "kunci turunan");
    assert_tanpa_rahasia(&action.display_exact(), &[TOKEN_SECRET], "display_exact");

    // Hash berasal dari nilai teredaksi, bukan rahasia mentah:
    // rahasia berbeda dengan bentuk teredaksi sama berkunci sama,
    // dan parse ulang deterministik.
    let (_, _, key_lain, _) = parse_remember("koreksi: jangan pakai token=xyz789");
    assert_eq!(key, key_lain);
    let (_, _, key_ulang, _) = parse_remember(input);
    assert_eq!(key, key_ulang);

    let outcome = simpan(input);
    assert!(outcome.redacted, "{}", outcome.entry.value);
    assert_eq!(outcome.entry.key, key);
    assert_tanpa_rahasia(&outcome.entry.value, &[TOKEN_SECRET], "nilai tersimpan");
    assert_tanpa_rahasia(
        &outcome.entry.key,
        &[TOKEN_SECRET, "token"],
        "kunci tersimpan",
    );
    assert_tanpa_rahasia(
        &outcome.entry.display_line(NOW),
        &[TOKEN_SECRET],
        "display tersimpan",
    );
}

#[test]
fn koreksi_jangan_pakai_sk_kunci_bersih() {
    let input = "koreksi: jangan pakai sk-1234567890abcdef";
    let action = parse_action(input);
    let (_, _, key, value) = parse_remember(input);
    assert_eq!(value, SK_SECRET, "nilai aksi mentah, bukan pra-redaksi");
    assert_kunci_fallback(&key, "larangan");
    assert_tanpa_rahasia(&key, &[SK_SECRET, "1234567890abcdef"], "kunci turunan");
    assert_tanpa_rahasia(&action.display_exact(), &[SK_SECRET], "display_exact");

    let (_, _, key_lain, _) = parse_remember("koreksi: jangan pakai sk-abcdef1234567890");
    assert_eq!(key, key_lain, "hash dari bentuk teredaksi yang sama");

    let outcome = simpan(input);
    assert!(outcome.redacted, "{}", outcome.entry.value);
    assert_eq!(outcome.entry.key, key);
    assert_tanpa_rahasia(&outcome.entry.value, &[SK_SECRET], "nilai tersimpan");
    assert_tanpa_rahasia(&outcome.entry.key, &[SK_SECRET], "kunci tersimpan");
    assert_tanpa_rahasia(
        &outcome.entry.display_line(NOW),
        &[SK_SECRET],
        "display tersimpan",
    );
}

#[test]
fn kunci_turunan_membuang_token_penanda_dan_label_rahasia() {
    // Label + penanda di tengah slug aturan dibuang, kata bersih
    // sesudahnya tetap jadi kunci yang terbaca.
    let (_, _, key, value) = parse_remember("koreksi: reset password akun email besok");
    assert_eq!(value, "reset password akun email besok");
    // Bentuk teredaksi redact_sensitive membuang kata sesudah
    // deskriptor akun email; yang dikunci di sini: label
    // password dan penanda tidak masuk kunci, kata bersih
    // deskriptornya bertahan.
    assert_eq!(key, "aturan reset akun email");
    assert_tanpa_rahasia(&key, &["password"], "kunci aturan");
    let outcome = simpan("koreksi: reset password akun email besok");
    assert!(outcome.redacted, "{}", outcome.entry.value);
    assert_tanpa_rahasia(&outcome.entry.key, &["password"], "kunci tersimpan");

    // Sasaran larangan sebagian bersih: bagian bersih jadi kunci,
    // token berlabel rahasia dibuang, bukan mati charset.
    let (_, _, key, value) = parse_remember("koreksi: jangan pakai Chrome token=abc123");
    assert_eq!(value, "Chrome token=abc123");
    assert_eq!(key, "larangan chrome");
    let outcome = simpan("koreksi: jangan pakai Chrome token=abc123");
    assert!(
        outcome.entry.value.contains("Chrome"),
        "{}",
        outcome.entry.value
    );
    assert_tanpa_rahasia(&outcome.entry.value, &[TOKEN_SECRET], "nilai tersimpan");
    assert_tanpa_rahasia(
        &outcome.entry.key,
        &[TOKEN_SECRET, "token"],
        "kunci tersimpan",
    );

    // Sasaran hanya label + rahasia: tidak ada token bersih,
    // fallback generik ber-hash, rahasia tidak di kunci/nilai.
    let (_, _, key, value) = parse_remember("koreksi: jangan pakai password hunter9");
    assert_eq!(value, "password hunter9");
    assert_kunci_fallback(&key, "larangan");
    assert_tanpa_rahasia(&key, &["password", "hunter9"], "kunci turunan");
    let outcome = simpan("koreksi: jangan pakai password hunter9");
    assert_tanpa_rahasia(&outcome.entry.value, &["hunter9"], "nilai tersimpan");
    assert_tanpa_rahasia(
        &outcome.entry.display_line(NOW),
        &["hunter9"],
        "display tersimpan",
    );

    // Rahasia telanjang di slug aturan menjadi penanda lalu
    // dibuang dari kunci; kata bersih di sekitarnya bertahan.
    let (_, _, key, _) = parse_remember("koreksi: pakai sk-1234567890abcdef saja");
    assert_eq!(key, "aturan pakai saja");
    let outcome = simpan("koreksi: pakai sk-1234567890abcdef saja");
    assert_tanpa_rahasia(&outcome.entry.value, &[SK_SECRET], "nilai tersimpan");
    assert_tanpa_rahasia(&outcome.entry.key, &[SK_SECRET], "kunci tersimpan");
}

#[test]
fn larangan_dan_aturan_biasa_tidak_berubah() {
    for input in [
        "mulai sekarang jangan pakai Microsoft Edge",
        "ingat jangan pakai Microsoft Edge",
    ] {
        let (_, _, key, value) = parse_remember(input);
        assert_eq!(key, "larangan microsoft edge", "{input}");
        assert_eq!(value, "Microsoft Edge", "{input}");
        let outcome = simpan(input);
        assert!(!outcome.redacted, "{input}: {}", outcome.entry.value);
        assert_eq!(outcome.entry.key, "larangan microsoft edge");
        assert_eq!(outcome.entry.value, "Microsoft Edge");
    }

    let (_, _, key, value) = parse_remember("koreksi: buka Chrome dulu sebelum Gmail");
    assert_eq!(key, "aturan buka chrome dulu sebelum");
    assert_eq!(value, "buka Chrome dulu sebelum Gmail");
    let outcome = simpan("koreksi: buka Chrome dulu sebelum Gmail");
    assert!(!outcome.redacted, "{}", outcome.entry.value);
    assert_eq!(outcome.entry.value, "buka Chrome dulu sebelum Gmail");
}

#[test]
fn ingat_jangan_pakai_rahasia_kunci_bersih() {
    // Mekanisme kunci dari sasaran mentah yang sama di jalur
    // ingat: tidak mati charset, tidak menyimpan rahasia di kunci.
    for (input, secret) in [
        ("ingat jangan pakai token=abc123", TOKEN_SECRET),
        ("ingat jangan pakai sk-1234567890abcdef", SK_SECRET),
    ] {
        let (_, _, key, _) = parse_remember(input);
        assert_kunci_fallback(&key, "larangan");
        assert_tanpa_rahasia(&key, &[secret], "kunci turunan");
        let outcome = simpan(input);
        assert!(outcome.redacted, "{input}: {}", outcome.entry.value);
        assert_tanpa_rahasia(&outcome.entry.value, &[secret], "nilai tersimpan");
        assert_tanpa_rahasia(&outcome.entry.key, &[secret], "kunci tersimpan");
        assert_tanpa_rahasia(
            &outcome.entry.display_line(NOW),
            &[secret],
            "display tersimpan",
        );
    }
}

#[test]
fn penanda_literal_dari_bos_ditolak_parser() {
    for input in [
        "koreksi: buka Chrome [direduksi]",
        "koreksi: jangan pakai Edge [direduksi]",
        "mulai sekarang jangan pakai [direduksi] hunter9",
        "koreksi: catatan <redacted> hunter9",
        "ingat jangan pakai Edge [direduksi]",
    ] {
        match parse_memory_command(input) {
            Some(Err(reason)) => assert!(
                reason.contains("penanda"),
                "{input}: alasan wajib soal penanda literal: {reason}"
            ),
            other => panic!("penanda literal wajib ditolak parser {input:?}: {other:?}"),
        }
    }
    // Pintu simpan tetap anti-pemalsuan untuk nilai langsung.
    let mut store = MemoryStore::in_memory();
    assert!(store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "catatan",
            "hunter9 [direduksi]",
            None,
        )
        .is_err());
    assert!(store.is_empty(NOW));
}

#[test]
fn redaksi_tak_pasti_ditolak_utuh_di_parser() {
    for input in [
        "koreksi: password saya hunter9",
        "koreksi: password adalah hunter9 besok",
        "koreksi: token=abc123 lalu buka Chrome",
        "koreksi: jangan pakai token=abc123 besok",
    ] {
        match parse_memory_command(input) {
            Some(Err(_)) => {}
            other => panic!("redaksi tak pasti wajib ditolak utuh {input:?}: {other:?}"),
        }
    }
}

#[test]
fn display_exact_semua_cabang_meredaksi_canonical_tetap_mentah() {
    let remember = MemoryAction::Remember {
        layer: MemoryLayer::Fact,
        kind: MemoryKind::Text,
        key: "catatan".to_string(),
        value: "token=abc123".to_string(),
        ttl_secs: None,
    };
    assert_tanpa_rahasia(
        &remember.display_exact(),
        &[TOKEN_SECRET],
        "display Remember",
    );
    assert!(
        remember
            .canonical_fields()
            .iter()
            .any(|f| f == "token=abc123"),
        "canonical Remember wajib mentah: {:?}",
        remember.canonical_fields()
    );

    let remember_sk_key = MemoryAction::Remember {
        layer: MemoryLayer::Fact,
        kind: MemoryKind::Text,
        key: SK_SECRET.to_string(),
        value: "biasa".to_string(),
        ttl_secs: None,
    };
    assert_tanpa_rahasia(
        &remember_sk_key.display_exact(),
        &[SK_SECRET],
        "display Remember kunci rahasia",
    );

    let update = MemoryAction::Update {
        layer: Some(MemoryLayer::Fact),
        key: "catatan".to_string(),
        value: "password=hunter9".to_string(),
        ttl_secs: None,
    };
    assert_tanpa_rahasia(&update.display_exact(), &["hunter9"], "display Update");
    assert!(
        update
            .canonical_fields()
            .iter()
            .any(|f| f == "password=hunter9"),
        "canonical Update wajib mentah: {:?}",
        update.canonical_fields()
    );

    let update_sk = MemoryAction::Update {
        layer: None,
        key: "catatan".to_string(),
        value: SK_SECRET.to_string(),
        ttl_secs: None,
    };
    assert_tanpa_rahasia(
        &update_sk.display_exact(),
        &[SK_SECRET],
        "display Update sk",
    );

    for action in [
        MemoryAction::Recall {
            layer: None,
            key: SK_SECRET.to_string(),
        },
        MemoryAction::Recall {
            layer: None,
            key: "token=abc123".to_string(),
        },
        MemoryAction::Forget {
            layer: None,
            key: SK_SECRET.to_string(),
        },
        MemoryAction::Forget {
            layer: None,
            key: "token=abc123".to_string(),
        },
        MemoryAction::List {
            layer: None,
            explorer: false,
        },
        MemoryAction::Repair,
        MemoryAction::Wipe,
    ] {
        assert_tanpa_rahasia(
            &action.display_exact(),
            &[SK_SECRET, TOKEN_SECRET],
            "display cabang memori",
        );
    }

    // Tampilan biasa tidak berubah oleh redaksi display.
    let biasa = MemoryAction::Remember {
        layer: MemoryLayer::Preference,
        kind: MemoryKind::Text,
        key: "warna favorit".to_string(),
        value: "biru".to_string(),
        ttl_secs: None,
    };
    assert!(
        biasa.display_exact().contains("'warna favorit' = biru"),
        "{}",
        biasa.display_exact()
    );
}

#[test]
fn rahasia_tidak_ada_di_berkas_persisten_dan_muat_ulang() {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "semar-audit-dobel-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = "koreksi: jangan pakai token=abc123";
    let (layer, kind, key, value) = parse_remember(input);
    {
        let mut store = MemoryStore::load(&dir);
        let outcome = store
            .remember(NOW, layer, kind, &key, &value, None)
            .expect("simpan persisten wajib lolos");
        assert!(outcome.redacted, "{}", outcome.entry.value);
    }
    let berkas = std::fs::read_to_string(dir.join(MEMORY_FILE)).unwrap();
    assert_tanpa_rahasia(&berkas, &[TOKEN_SECRET], "berkas persisten");
    let mut reloaded = MemoryStore::load(&dir);
    assert!(!reloaded.is_broken(), "{:?}", reloaded.broken_reason());
    let entry = reloaded
        .recall(NOW, None, &key)
        .unwrap()
        .expect("entri teredaksi wajib terbaca ulang");
    assert_tanpa_rahasia(&entry.value, &[TOKEN_SECRET], "nilai muat ulang");
    assert_tanpa_rahasia(&entry.key, &[TOKEN_SECRET, "token"], "kunci muat ulang");
    assert_tanpa_rahasia(
        &entry.display_line(NOW),
        &[TOKEN_SECRET],
        "display muat ulang",
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fallback_aturan_dan_frasa_label_tersimpan_bersih() {
    // Aturan yang isinya hanya rahasia: kunci fallback generik,
    // bukan slug berisi label/penanda/rahasia.
    for (input, secret) in [
        ("koreksi: token=abc123", TOKEN_SECRET),
        ("koreksi: password hunter9", "hunter9"),
        ("koreksi: jangan pakai kata sandi hunter9", "hunter9"),
        ("koreksi: jangan pakai api key hunter9", "hunter9"),
    ] {
        let (_, _, key, _) = parse_remember(input);
        let awalan = if input.contains("jangan pakai") {
            "larangan"
        } else {
            "aturan"
        };
        assert_kunci_fallback(&key, awalan);
        assert_tanpa_rahasia(&key, &[secret, "password", "sandi"], "kunci fallback");
        let outcome = simpan(input);
        assert!(outcome.redacted, "{input}: {}", outcome.entry.value);
        assert_tanpa_rahasia(&outcome.entry.value, &[secret], "nilai tersimpan");
        assert_tanpa_rahasia(&outcome.entry.key, &[secret], "kunci tersimpan");
        assert_tanpa_rahasia(
            &outcome.entry.display_line(NOW),
            &[secret],
            "display tersimpan",
        );
    }
}

#[test]
fn update_satu_pintu_dan_display_line_mentah_tidak_bocor() {
    let action = parse_action("ubah memori catatan menjadi token=abc123");
    assert_tanpa_rahasia(
        &action.display_exact(),
        &[TOKEN_SECRET],
        "display Update parser",
    );
    assert!(
        action
            .canonical_fields()
            .iter()
            .any(|f| f == "token=abc123"),
        "canonical Update wajib mentah: {:?}",
        action.canonical_fields()
    );
    let mut store = MemoryStore::in_memory();
    store
        .remember(
            NOW,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "catatan",
            "awal",
            None,
        )
        .unwrap();
    let outcome = store
        .update(NOW, None, "catatan", "token=abc123", None)
        .expect("update nilai mentah berrahasia wajib lolos teredaksi");
    assert!(outcome.redacted, "{}", outcome.entry.value);
    assert_tanpa_rahasia(
        &outcome.entry.value,
        &[TOKEN_SECRET],
        "nilai update tersimpan",
    );

    // Entri yang dibangun mentah di luar jalur simpan pun tidak
    // membocorkan rahasia lewat baris tampilannya.
    let mentah = semar::memory::MemoryEntry {
        layer: MemoryLayer::Fact,
        kind: MemoryKind::Text,
        key: SK_SECRET.to_string(),
        value: "token=abc123".to_string(),
        created_unix: NOW,
        updated_unix: NOW,
        expires_unix: None,
        revision: 1,
    };
    assert_tanpa_rahasia(
        &mentah.display_line(NOW),
        &[SK_SECRET, TOKEN_SECRET],
        "display_line mentah",
    );
}

#[test]
fn larangan_panjang_tidak_mati_batas_kunci() {
    let input = "koreksi: jangan pakai aplikasi penjelajah lama yang sangat lambat \
                 dan sering macet di laptop";
    let (_, _, key, value) = parse_remember(input);
    assert!(key.starts_with("larangan aplikasi penjelajah"), "{key}");
    assert!(key.len() <= 64, "kunci wajib muat batas: {key}");
    assert_eq!(normalize_key(&key).unwrap(), key);
    assert!(value.contains("sering macet"), "{value}");
    let outcome = simpan(input);
    assert_eq!(outcome.entry.key, key);
    assert_eq!(outcome.entry.value, value);
}
