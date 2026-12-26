//! Corpus + tes disk modul persist (persistensi learn/semantik)
//! lewat API publik `semar::persist`.
//!
//! Corpus bersifat kombinatorial-nyata: topik x bentuk nilai,
//! mutasi byte/trunkasi snapshot, bentuk rahasia x konteks,
//! teks jinak yang tidak boleh diredaksi, plus perilaku disk
//! nyata (atomik, karantina, forget/wipe, symlink, izin).
//! Setiap kasus diasersi sendiri-sendiri dan dihitung; jalankan
//! dengan `-- --nocapture` untuk angka.

use semar::persist::{
    contains_secret, decode_snapshot, encode_snapshot, is_managed_file_name,
    is_quarantine_file_name, is_tmp_file_name, redact_secrets, PersistError, PersistStore, Record,
    StoreKind, FORMAT_VERSION, MAGIC, MAX_FILE_BYTES, MAX_KEY_BYTES, MAX_QUARANTINE_FILES,
    MAX_RECORDS, MAX_VALUE_BYTES, REDACTION_MARKER,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("semar-persist-{label}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record(key: &str, value: &str, updated_at: i64) -> Record {
    Record {
        key: key.to_string(),
        value: value.to_string(),
        updated_at,
    }
}

fn map_of(records: Vec<Record>) -> BTreeMap<String, Record> {
    records.into_iter().map(|r| (r.key.clone(), r)).collect()
}

// ----------------------------------------------------------------
// Corpus terhitung >= 300 kasus
// ----------------------------------------------------------------

#[test]
fn corpus_persist() {
    let mut cases = 0usize;

    // 1) Roundtrip encode/decode: topik x bentuk nilai.
    let topics = [
        "buka chrome",
        "tutup jendela",
        "atur volume",
        "pilih lagu",
        "kirim pesan",
        "simpan berkas",
        "jadwal rapat",
        "cuaca besok",
        "nama kucing",
        "alamat kantor",
        "resep kopi",
        "latihan pagi",
        "buku favorit",
        "film terakhir",
        "warna tema",
        "bahasa antarmuka",
        "ukuran huruf",
        "mode malam",
        "pengingat obat",
        "rute pulang",
        "harga tiket",
        "stok beras",
        "jadwal kereta",
        "kontak dokter",
        "hobi melukis",
        "tim sepak bola",
        "lagu pengantar",
        "tanaman balkon",
        "kunci cadangan",
        "catatan belanja",
    ];
    let shapes: Vec<String> = vec![
        "nilai sederhana".to_string(),
        "dengan\ttab dan\nbaris baru\r\ncampuran".to_string(),
        "unicode: café, naïve, 日本語, emoji 🐱🚀, aksara Jawa ꦱꦼꦩꦂ".to_string(),
        "backslash \\ dan \\\\ ganda serta \\t literal".to_string(),
        "".to_string(),
        "tanda baca: !@#$%^&*()_+-=[]{}|;':\",./<>?`~".to_string(),
        "x".repeat(500),
        "  spasi  di  tepi  ".to_string(),
    ];
    for (ti, topic) in topics.iter().enumerate() {
        for (si, shape) in shapes.iter().enumerate() {
            let kind = if (ti + si) % 2 == 0 {
                StoreKind::Learn
            } else {
                StoreKind::Semantic
            };
            let input = map_of(vec![record(topic, shape, 1_700_000_000 + ti as i64)]);
            let bytes = encode_snapshot(kind, &input).unwrap();
            let decoded = decode_snapshot(kind, &bytes).unwrap();
            assert_eq!(decoded, input, "roundtrip {topic} bentuk {si}");
            // Jenis lain harus menolak berkas yang sama.
            let other = if kind == StoreKind::Learn {
                StoreKind::Semantic
            } else {
                StoreKind::Learn
            };
            assert!(matches!(
                decode_snapshot(other, &bytes),
                Err(PersistError::KindMismatch { .. })
            ));
            cases += 2;
        }
    }

    // 2) Snapshot multi-rekaman: urutan, jumlah, updated_at ekstrem.
    for n in [0usize, 1, 2, 3, 10, 50, 200] {
        let records: Vec<Record> = (0..n)
            .map(|i| {
                record(
                    &format!("kunci-{i:04}"),
                    &format!("nilai {i}"),
                    [0, -1, i64::MAX, 1_767_225_600][i % 4],
                )
            })
            .collect();
        let input = map_of(records);
        let bytes = encode_snapshot(StoreKind::Semantic, &input).unwrap();
        assert_eq!(decode_snapshot(StoreKind::Semantic, &bytes).unwrap(), input);
        cases += 1;
    }

    // 3) Korupsi: balik byte di banyak posisi -> selalu ditolak.
    let base = encode_snapshot(
        StoreKind::Learn,
        &map_of(vec![
            record("alpha", "satu dua tiga", 100),
            record("beta", "empat lima enam", 200),
            record("gamma", "tujuh delapan", 300),
        ]),
    )
    .unwrap();
    for pos in (0..base.len()).step_by(3) {
        let mut mutated = base.clone();
        mutated[pos] ^= 0xFF;
        assert!(
            decode_snapshot(StoreKind::Learn, &mutated).is_err(),
            "mutasi byte {pos} harus ditolak"
        );
        cases += 1;
    }
    // Trunkasi di banyak panjang -> selalu ditolak.
    for len in (0..base.len()).step_by(5) {
        assert!(decode_snapshot(StoreKind::Learn, &base[..len]).is_err());
        cases += 1;
    }
    // Sampah tambahan di ekor -> ditolak (panjang payload ketat).
    for extra in ["x", "\n", "baris\t1\tsusulan\n", "   ", "\0\0"] {
        let mut grown = base.clone();
        grown.extend_from_slice(extra.as_bytes());
        assert!(decode_snapshot(StoreKind::Learn, &grown).is_err());
        cases += 1;
    }

    // 4) Kepala format rusak buatan tangan.
    let payload = "kunci\t1\tnilai\n";
    let good_sum = semar::sha256::sha256_hex(payload.as_bytes());
    let headers = [
        format!("SALAH\t1\tlearn\t1\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\tx\tlearn\t1\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\t1\tasing\t1\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\t1\tlearn\tx\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\t1\tlearn\t2\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\t1\tlearn\t0\t{}\t{good_sum}\n", payload.len()),
        format!("{MAGIC}\t1\tlearn\t1\t999\t{good_sum}\n"),
        format!(
            "{MAGIC}\t1\tlearn\t1\t{}\t{}\n",
            payload.len(),
            "0".repeat(64)
        ),
        format!("{MAGIC}\t1\tlearn\t1\t{}\tpendek\n", payload.len()),
        format!("{MAGIC}\t1\tlearn\t1\t{}\n", payload.len()),
        format!(
            "{MAGIC}\t1\tlearn\t1\t{}\t{good_sum}\textra\n",
            payload.len()
        ),
        format!(
            "{MAGIC}\t1\tlearn\t{}\t0\t{}\n",
            MAX_RECORDS + 1,
            semar::sha256::sha256_hex(b"")
        ),
    ];
    for header in &headers {
        let mut bytes = header.as_bytes().to_vec();
        bytes.extend_from_slice(payload.as_bytes());
        assert!(
            decode_snapshot(StoreKind::Learn, &bytes).is_err(),
            "kepala rusak harus ditolak: {header:?}"
        );
        cases += 1;
    }
    // Versi masa depan -> UnsupportedVersion yang jelas.
    let future = format!(
        "{MAGIC}\t{}\tlearn\t1\t{}\t{good_sum}\n{payload}",
        FORMAT_VERSION + 1,
        payload.len()
    );
    assert!(matches!(
        decode_snapshot(StoreKind::Learn, future.as_bytes()),
        Err(PersistError::UnsupportedVersion(v)) if v == FORMAT_VERSION + 1
    ));
    cases += 1;

    // 5) Payload rusak dengan checksum BENAR (penyerang tahu format).
    let bad_payloads = [
        "kunci\tbukanangka\tnilai\n",
        "kunci\t1\n",
        "kunci\t1\tnilai\textra\n",
        "\t1\tnilai\n",
        "beta\t1\tsatu\nalpha\t2\tdua\n", // tidak terurut
        "sama\t1\tsatu\nsama\t2\tdua\n",  // duplikat
        "kunci\\q\t1\tnilai\n",           // escape asing
        "kunci\\x1\t1\tnilai\n",          // escape tak lengkap
        "kunci\\xff\t1\tnilai\n",         // escape bukan kontrol
        "kunci\t1\tnilai\r\n",            // CR mentah
        "kunci\t1\tnilai",                // tanpa newline akhir
        "\n",                             // baris kosong
    ];
    for bad in bad_payloads {
        let count = bad.matches('\n').count().max(1);
        let bytes = format!(
            "{MAGIC}\t{FORMAT_VERSION}\tlearn\t{count}\t{}\t{}\n{bad}",
            bad.len(),
            semar::sha256::sha256_hex(bad.as_bytes())
        );
        assert!(
            decode_snapshot(StoreKind::Learn, bytes.as_bytes()).is_err(),
            "payload rusak harus ditolak: {bad:?}"
        );
        cases += 1;
    }
    // Payload bukan UTF-8 dengan checksum benar.
    let raw: &[u8] = b"kunci\t1\t\xff\xfe\n";
    let mut bytes = format!(
        "{MAGIC}\t{FORMAT_VERSION}\tlearn\t1\t{}\t{}\n",
        raw.len(),
        semar::sha256::sha256_hex(raw)
    )
    .into_bytes();
    bytes.extend_from_slice(raw);
    assert!(decode_snapshot(StoreKind::Learn, &bytes).is_err());
    cases += 1;

    // 6) Redaksi: label x pemisah x nilai rahasia.
    let labels = [
        "password",
        "passwd",
        "kata sandi",
        "katasandi",
        "api key",
        "api_key",
        "apikey",
        "secret",
        "token",
        "otp",
        "pin",
        "sandi",
        "authorization",
        "cookie",
        "session",
        "private key",
        "access token",
    ];
    for label in labels {
        for sep in [": ", "=", ":=", " => "] {
            let secret = "RahasiaKuat123";
            let text = format!("catatan {label}{sep}{secret} selesai");
            let (clean, changed) = redact_secrets(&text);
            assert!(
                changed && !clean.contains(secret),
                "label {label}{sep:?}: {clean}"
            );
            assert!(clean.contains(REDACTION_MARKER));
            assert!(contains_secret(&text));
            cases += 1;
        }
        // Bentuk spasi + nilai berbentuk kredensial.
        let text = format!("{label} Xy9KuatSekali");
        let (clean, _) = redact_secrets(&text);
        assert!(
            !clean.contains("Xy9KuatSekali"),
            "label spasi {label}: {clean}"
        );
        cases += 1;
    }

    // 7) Redaksi bentuk token/penyedia/URL/PEM/kartu/JWT.
    let secret_texts: Vec<(String, &str)> = vec![
        (
            "kunci sk-1234567890abcdefghij dipakai".into(),
            "sk-1234567890abcdefghij",
        ),
        (
            concat!("sk_live_51H7ex", "ampleKEYvalue99").into(),
            concat!("sk_live_51H7ex", "ampleKEYvalue99"),
        ),
        (
            "ghp_1234567890abcdefghijklmnopqrstuv".into(),
            "ghp_1234567890abcdefghijklmnopqrstuv",
        ),
        (
            "github_pat_11ABCDEFG0aBcDeFgHiJkL".into(),
            "github_pat_11ABCDEFG0aBcDeFgHiJkL",
        ),
        (
            concat!("glpat-1234567", "890abcdefghij").into(),
            concat!("glpat-1234567", "890abcdefghij"),
        ),
        (
            "xoxb-123456789012-abcdefghijkl".into(),
            "xoxb-123456789012-abcdefghijkl",
        ),
        (
            "AIzaSyA1234567890abcdefghijklmnopqrstu".into(),
            "AIzaSyA1234567890abcdefghijklmnopqrstu",
        ),
        (
            "hf_1234567890abcdefghijklmnopqrstuv".into(),
            "hf_1234567890abcdefghijklmnopqrstuv",
        ),
        ("AKIAIOSFODNN7EXAMPLE".into(), "AKIAIOSFODNN7EXAMPLE"),
        (
            "Bearer abcDEF123456ghiJKL789".into(),
            "abcDEF123456ghiJKL789",
        ),
        ("bearer xyzABC987654".into(), "xyzABC987654"),
        (
            "https://pengguna:SandiRahasia9@contoh.id/jalur".into(),
            "SandiRahasia9",
        ),
        (
            "postgres://admin:P4ssw0rdKuat@db.internal:5432/app".into(),
            "P4ssw0rdKuat",
        ),
        (
            "kartu 4111 1111 1111 1111 tercatat".into(),
            "4111 1111 1111 1111",
        ),
        (
            "kartu 5500-0055-5555-5559 tercatat".into(),
            "5500-0055-5555-5559",
        ),
        ("nomor 1234567890123456 panjang".into(), "1234567890123456"),
        (
            concat!(
                "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkw",
                "In0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJVadQssw5c"
            )
            .into(),
            "eyJhbGciOiJIUzI1NiJ9",
        ),
        (
            "hash 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 selesai".into(),
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        ),
        (
            "token AbC123xYz789QwErTy456UiOp".into(),
            "AbC123xYz789QwErTy456UiOp",
        ),
        ("otp 482910 jangan dibagikan".into(), "482910"),
        ("pin 135790 rahasia".into(), "135790"),
        ("kata sandi adalah KucingTerbang7".into(), "KucingTerbang7"),
        ("password adalah kucingku".into(), "kucingku"),
        (
            concat!(
                concat!("-----BEGIN PRIVATE KEY", "-----\nMIIEvQIBADANBgk"),
                concat!("qhkiG9w0BAQEFAASC\n---", "--END PRIVATE KEY-----")
            )
            .into(),
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC",
        ),
        (
            concat!("-----BEGIN RSA PRIVATE ", "KEY-----\nMIIBOgIBAAJBAK").into(),
            "MIIBOgIBAAJBAK",
        ),
        ("pass\u{200b}word: Tersembunyi9".into(), "Tersembunyi9"),
        ("api\u{feff}_key = NilaiRahasia8".into(), "NilaiRahasia8"),
        ("\"password\": \"DalamKutip7\"".into(), "DalamKutip7"),
        ("password='KutipTunggal6'".into(), "KutipTunggal6"),
    ];
    for (text, secret) in &secret_texts {
        let (clean, changed) = redact_secrets(text);
        assert!(changed, "harus berubah: {text:?}");
        assert!(
            !clean.contains(secret),
            "rahasia bocor {secret} di {clean:?}"
        );
        assert!(contains_secret(text), "contains_secret {text:?}");
        cases += 1;
    }

    // 8) Teks jinak TIDAK diredaksi (anti over-redaksi).
    let benign = [
        "token bucket membatasi laju permintaan",
        "pinjam buku di perpustakaan besok",
        "sandi morse dipelajari di pramuka",
        "secret santa di kantor minggu depan",
        "session belajar pagi bersama teman",
        "cookie resep cokelat buatan ibu",
        "authorization flow oauth dijelaskan",
        "buka chrome lalu putar lagu favorit",
        "jadwal rapat jam sembilan pagi",
        "kucing tidur di atas karpet biru",
        "harga beras naik sedikit bulan ini",
        "password manager membantu mengingat", // tanpa pemisah/nilai kredensial: "manager" jinak
        "tokenisasi teks bahasa indonesia",
        "pindah rumah ke semarang tahun depan",
        "secretary kantor mencatat notulen",
        "tanggal 2026-12-26 adalah hari sabtu",
        "nomor antrean 12345 dipanggil",
        "versi aplikasi 1.2.3 sudah rilis",
        "alamat https://contoh.id/halaman publik",
        "email pengguna@contoh.id terdaftar",
    ];
    for text in benign {
        let (clean, changed) = redact_secrets(text);
        assert_eq!(clean, text, "teks jinak berubah: {text:?}");
        assert!(!changed);
        assert!(!contains_secret(text), "jinak terdeteksi rahasia: {text:?}");
        cases += 1;
    }

    // 9) Rahasia di snapshot tidak pernah sampai ke byte encode,
    //    dan berkas buatan tangan berrahasia diredaksi saat decode.
    for (i, (text, secret)) in secret_texts.iter().enumerate() {
        let input = map_of(vec![record(&format!("catatan-{i}"), text, 42)]);
        let bytes = encode_snapshot(StoreKind::Learn, &input).unwrap();
        let on_disk = String::from_utf8(bytes.clone()).unwrap();
        assert!(
            !on_disk.contains(secret),
            "rahasia di byte encode: {secret}"
        );
        let decoded = decode_snapshot(StoreKind::Learn, &bytes).unwrap();
        assert!(!decoded.values().next().unwrap().value.contains(secret));
        cases += 1;
    }

    // 10) Batas kunci/nilai/jumlah/ukuran pada encode.
    assert!(encode_snapshot(
        StoreKind::Learn,
        &map_of(vec![record(&"k".repeat(MAX_KEY_BYTES), "v", 1)])
    )
    .is_ok());
    assert!(matches!(
        encode_snapshot(
            StoreKind::Learn,
            &map_of(vec![record(&"k".repeat(MAX_KEY_BYTES + 1), "v", 1)])
        ),
        Err(PersistError::InvalidKey)
    ));
    assert!(encode_snapshot(
        StoreKind::Learn,
        &map_of(vec![record("k", &"v".repeat(MAX_VALUE_BYTES), 1)])
    )
    .is_ok());
    assert!(matches!(
        encode_snapshot(
            StoreKind::Learn,
            &map_of(vec![record("k", &"v".repeat(MAX_VALUE_BYTES + 1), 1)])
        ),
        Err(PersistError::InvalidValue)
    ));
    assert!(matches!(
        encode_snapshot(StoreKind::Learn, &map_of(vec![record("", "v", 1)])),
        Err(PersistError::InvalidKey)
    ));
    assert!(matches!(
        encode_snapshot(StoreKind::Learn, &map_of(vec![record("a\tb", "v", 1)])),
        Err(PersistError::InvalidKey)
    ));
    let too_many: Vec<Record> = (0..=MAX_RECORDS)
        .map(|i| record(&format!("k{i:05}"), "v", 1))
        .collect();
    assert!(matches!(
        encode_snapshot(StoreKind::Learn, &map_of(too_many)),
        Err(PersistError::TooLarge(_))
    ));
    assert!(matches!(
        decode_snapshot(StoreKind::Learn, &vec![b'x'; MAX_FILE_BYTES + 1]),
        Err(PersistError::TooLarge(_))
    ));
    cases += 8;

    // 11) Pola nama berkas terkelola (anti traversal).
    let managed = [
        "learn.semar",
        "learn.semar.corrupt-1",
        "learn.semar.corrupt-999999",
        "learn.semar.tmp-123-0",
        "learn.semar.tmp-1-987654",
    ];
    for name in managed {
        assert!(is_managed_file_name(StoreKind::Learn, name), "{name}");
        cases += 1;
    }
    let unmanaged = [
        "../learn.semar",
        "semantic.semar",
        "semantic.semar.corrupt-1",
        "learn.semar.corrupt-",
        "learn.semar.corrupt-abc",
        "learn.semar.corrupt-1.tmp",
        "learn.semar.tmp-abc-def",
        "learn.semar.tmp-1",
        "learn.semar.bak",
        "learn.semar2",
        "/etc/passwd",
        "..\\learn.semar",
        "learn.semar/corrupt-1",
        "",
    ];
    for name in unmanaged {
        assert!(!is_managed_file_name(StoreKind::Learn, name), "{name}");
        cases += 1;
    }
    assert!(is_quarantine_file_name(
        StoreKind::Semantic,
        "semantic.semar.corrupt-3"
    ));
    assert!(is_tmp_file_name(
        StoreKind::Semantic,
        "semantic.semar.tmp-42-7"
    ));
    assert_eq!(StoreKind::Learn.file_name(), "learn.semar");
    assert_eq!(StoreKind::Semantic.file_name(), "semantic.semar");
    cases += 4;

    println!("corpus persist: {cases} kasus");
    assert!(cases >= 300, "corpus harus >=300 kasus, dapat {cases}");
}

// ----------------------------------------------------------------
// Perilaku disk nyata
// ----------------------------------------------------------------

#[test]
fn simpan_muat_lintas_sesi() {
    let dir = TempDir::new("lintas");
    let (mut store, report) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(report.fresh && report.records == 0 && store.is_empty());
    store
        .put("buka chrome", "dulu chrom, benar chrome", 100)
        .unwrap();
    store.put("nama kucing", "Mochi", 200).unwrap();
    let saved = store.save().unwrap();
    assert_eq!(saved.records, 2);
    assert!(saved.bytes > 0);
    drop(store);

    // Sesi baru: muat ulang dari disk.
    let (store2, report2) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(!report2.fresh && report2.records == 2);
    assert_eq!(store2.get("nama kucing").unwrap().value, "Mochi");
    assert_eq!(store2.get("buka chrome").unwrap().updated_at, 100);
    assert_eq!(store2.len(), 2);
    // Berkas utama tepat di direktori kanonik dengan nama tetap.
    assert_eq!(
        store2.file_path(),
        std::fs::canonicalize(dir.path())
            .unwrap()
            .join("learn.semar")
    );
    // Tidak ada sisa berkas sementara.
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["learn.semar".to_string()]);
}

#[test]
fn direktori_bersarang_dibuat_dan_dotdot_dikanonikalisasi() {
    let dir = TempDir::new("nested");
    let nested = dir.path().join("a").join("b").join("..").join("c");
    let (mut store, _) = PersistStore::open(&nested, StoreKind::Semantic).unwrap();
    store
        .put_and_save("fakta", "semarang kota atlas", 1)
        .unwrap();
    // Jalur berkas tidak memuat komponen ..
    assert!(!store.file_path().to_string_lossy().contains(".."));
    assert!(store.file_path().exists());
    let (again, report) = PersistStore::open(&nested, StoreKind::Semantic).unwrap();
    assert_eq!(report.records, 1);
    assert_eq!(again.get("fakta").unwrap().value, "semarang kota atlas");
}

#[test]
fn rahasia_tidak_pernah_ke_disk() {
    let dir = TempDir::new("rahasia");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    let outcome = store
        .put(
            "catatan",
            "password: JanganBocor123 dan token AbC123xYz789QwErTy456",
            5,
        )
        .unwrap();
    assert!(outcome.redacted);
    store.save().unwrap();
    let raw = std::fs::read_to_string(store.file_path()).unwrap();
    assert!(!raw.contains("JanganBocor123"));
    assert!(!raw.contains("AbC123xYz789QwErTy456"));
    assert!(raw.contains(REDACTION_MARKER));
    let (again, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    assert!(!again.get("catatan").unwrap().value.contains("JanganBocor"));
}

#[test]
fn berkas_rusak_dikarantina_bukan_ditimpa() {
    let dir = TempDir::new("karantina");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    store.put_and_save("alpha", "satu", 1).unwrap();
    let path = store.file_path();
    drop(store);
    // Rusakkan payload tanpa memperbaiki checksum.
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 2;
    bytes[last] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();

    let (mut store2, report) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(store2.is_empty());
    let quarantined = report.quarantined.expect("harus dikarantina");
    assert!(quarantined.exists());
    assert!(is_quarantine_file_name(
        StoreKind::Learn,
        quarantined.file_name().unwrap().to_str().unwrap()
    ));
    assert!(report.quarantine_reason.is_some());
    assert!(!path.exists(), "berkas rusak sudah dipindah");
    // Isi karantina utuh (tidak ditimpa).
    assert_eq!(std::fs::read(&quarantined).unwrap(), bytes);
    // Toko bisa dipakai lagi sesudah karantina.
    store2.put_and_save("baru", "bersih", 2).unwrap();
    let (store3, report3) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert_eq!(report3.records, 1);
    assert_eq!(store3.get("baru").unwrap().value, "bersih");
}

#[test]
fn berkas_terlalu_besar_dikarantina_tanpa_dimuat() {
    let dir = TempDir::new("besar");
    let path = dir.path().join("semantic.semar");
    std::fs::write(&path, vec![b'x'; MAX_FILE_BYTES + 1]).unwrap();
    let (store, report) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    assert!(store.is_empty());
    assert!(report.quarantined.is_some());
    assert!(!path.exists());
}

#[test]
fn karantina_dibatasi_yang_tertua_dibuang() {
    let dir = TempDir::new("karantina-batas");
    for n in 1..=MAX_QUARANTINE_FILES {
        std::fs::write(
            dir.path().join(format!("learn.semar.corrupt-{n}")),
            format!("rusak {n}"),
        )
        .unwrap();
    }
    std::fs::write(dir.path().join("learn.semar"), b"bukan format").unwrap();
    let (store, report) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(report.quarantined.is_some());
    assert_eq!(
        store.quarantine_paths().unwrap().len(),
        MAX_QUARANTINE_FILES
    );
}

#[test]
fn forget_menghapus_dari_disk_dan_karantina() {
    let dir = TempDir::new("forget");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    store
        .put("rahasia-pribadi", "isi yang harus hilang", 1)
        .unwrap();
    store.put("tetap", "isi yang tinggal", 2).unwrap();
    store.save().unwrap();
    // Karantina lama yang mungkin memuat kunci itu.
    std::fs::write(
        dir.path().join("learn.semar.corrupt-1"),
        "rahasia-pribadi isi yang harus hilang",
    )
    .unwrap();

    let report = store.forget("rahasia-pribadi").unwrap();
    assert!(report.removed);
    assert_eq!(report.quarantines_removed, 1);
    let raw = std::fs::read_to_string(store.file_path()).unwrap();
    assert!(!raw.contains("rahasia-pribadi"));
    assert!(!raw.contains("isi yang harus hilang"));
    assert!(raw.contains("tetap"));
    assert!(store.quarantine_paths().unwrap().is_empty());
    drop(store);
    let (again, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(!again.contains("rahasia-pribadi"));
    assert!(again.contains("tetap"));
    // Forget kunci yang tidak ada: jujur false, disk tetap sah.
    let mut again = again;
    let report2 = again.forget("tidak-ada").unwrap();
    assert!(!report2.removed);
    let (third, r3) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert_eq!(r3.records, 1);
    assert!(third.contains("tetap"));
}

#[test]
fn wipe_menghapus_semua_berkas_terkelola_saja() {
    let dir = TempDir::new("wipe");
    let (mut learn, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    learn.put_and_save("alpha", "satu", 1).unwrap();
    let (mut semantic, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    semantic.put_and_save("fakta", "dua", 1).unwrap();
    std::fs::write(dir.path().join("learn.semar.corrupt-1"), "rusak").unwrap();
    std::fs::write(dir.path().join("learn.semar.tmp-999-0"), "sisa").unwrap();
    std::fs::write(dir.path().join("berkas-asing.txt"), "jangan disentuh").unwrap();

    let report = learn.wipe().unwrap();
    assert_eq!(report.files_removed, 3);
    assert!(report.bytes_zeroed > 0);
    assert!(learn.is_empty());
    assert!(!dir.path().join("learn.semar").exists());
    assert!(!dir.path().join("learn.semar.corrupt-1").exists());
    assert!(!dir.path().join("learn.semar.tmp-999-0").exists());
    // Jenis lain + berkas asing utuh.
    assert!(dir.path().join("semantic.semar").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("berkas-asing.txt")).unwrap(),
        "jangan disentuh"
    );
    // Sesudah wipe toko bisa mulai lagi dari nol.
    learn.put_and_save("baru", "lagi", 2).unwrap();
    let (again, r) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert_eq!(r.records, 1);
    assert!(again.contains("baru"));
    // Wipe kedua pada toko kosong-isi tetap menghapus berkasnya.
    let mut again = again;
    assert_eq!(again.wipe().unwrap().files_removed, 1);
    let (_, r2) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(r2.fresh);
}

#[test]
fn simpan_berulang_selalu_utuh_dan_terbaru() {
    let dir = TempDir::new("atomik");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    for i in 0..60 {
        store
            .put_and_save("penghitung", &format!("nilai-{i}"), i)
            .unwrap();
        // Setiap keadaan di disk selalu bisa didekode utuh.
        let raw = std::fs::read(store.file_path()).unwrap();
        let decoded = decode_snapshot(StoreKind::Semantic, &raw).unwrap();
        assert_eq!(decoded["penghitung"].value, format!("nilai-{i}"));
        assert_eq!(decoded["penghitung"].updated_at, i);
    }
    // reload melihat tulisan penulis lain di direktori sama.
    let (mut other, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    other.put_and_save("dari-lain", "halo", 99).unwrap();
    let report = store.reload().unwrap();
    assert_eq!(report.records, 2);
    assert!(store.contains("dari-lain"));
}

#[test]
fn batas_toko_dan_validasi_put() {
    let dir = TempDir::new("batas");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(matches!(
        store.put("", "v", 1),
        Err(PersistError::InvalidKey)
    ));
    assert!(matches!(
        store.put(&"k".repeat(MAX_KEY_BYTES + 1), "v", 1),
        Err(PersistError::InvalidKey)
    ));
    assert!(matches!(
        store.put("k", &"v".repeat(MAX_VALUE_BYTES + 1), 1),
        Err(PersistError::InvalidValue)
    ));
    assert!(matches!(
        store.put("k", "kontrol\u{1}jahat", 1),
        Err(PersistError::InvalidValue)
    ));
    // Nilai dengan tab/newline sah.
    store.put("multi", "baris\t1\nbaris 2", 1).unwrap();
    store.save().unwrap();
    let (again, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert_eq!(again.get("multi").unwrap().value, "baris\t1\nbaris 2");
}

#[cfg(unix)]
#[test]
fn symlink_target_ditolak_dan_tidak_diikuti() {
    let dir = TempDir::new("symlink");
    let outside = dir.path().join("di-luar.txt");
    std::fs::write(&outside, "isi luar").unwrap();
    std::os::unix::fs::symlink(&outside, dir.path().join("learn.semar")).unwrap();
    // Muat menolak symlink.
    assert!(matches!(
        PersistStore::open(dir.path(), StoreKind::Learn),
        Err(PersistError::SymlinkRefused(_))
    ));
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "isi luar");
}

#[cfg(unix)]
#[test]
fn izin_berkas_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("izin");
    let (mut store, _) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    store.put_and_save("k", "v", 1).unwrap();
    let mode = std::fs::metadata(store.file_path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn jenis_salah_di_disk_dikarantina() {
    let dir = TempDir::new("jenis");
    let (mut semantic, _) = PersistStore::open(dir.path(), StoreKind::Semantic).unwrap();
    semantic.put_and_save("fakta", "x", 1).unwrap();
    drop(semantic);
    // Berkas semantic disalin menimpa nama learn.
    std::fs::copy(
        dir.path().join("semantic.semar"),
        dir.path().join("learn.semar"),
    )
    .unwrap();
    let (learn, report) = PersistStore::open(dir.path(), StoreKind::Learn).unwrap();
    assert!(learn.is_empty());
    assert!(report.quarantined.is_some());
    assert!(report.quarantine_reason.unwrap().contains("semantic"));
}
