//! Benchmark + corpus besar modul learn (peningkatan 7) dan
//! semantic (peningkatan 8).
//!
//! Modul belum dihubungkan ke `lib.rs` (berkas lama tidak
//! diubah), jadi tes memuatnya langsung lewat `#[path]`.
//!
//! Corpus bersifat kombinatorial-nyata: topik x versi koreksi x
//! titik waktu bi-temporal, pola sukses/gagal skill, frasa miss,
//! dokumen x kueri parafrasa/typo, kisi umur x akses x tingkat
//! konsolidasi. Setiap kasus diasersi sendiri-sendiri dan
//! dihitung; jalankan dengan `-- --nocapture` untuk angka.

// learn/semantic kini memakai penyaring rahasia routing.
#[allow(dead_code)]
#[path = "../src/learn.rs"]
mod learn;
#[allow(dead_code)]
#[path = "../src/routing.rs"]
mod routing;
#[allow(dead_code)]
#[path = "../src/semantic.rs"]
mod semantic;
#[allow(dead_code)]
#[path = "../src/sha256.rs"]
mod sha256;

use learn::{LearnError, LearnStore};
use semantic::{MemoryOp, SemanticError, SemanticStore, Tier};

const DAY: i64 = 86_400;
const T0: i64 = 1_767_225_600; // 2026-01-01 UTC

fn day(n: i64) -> i64 {
    T0 + n * DAY
}

// ----------------------------------------------------------------
// Learn: benchmark 200 topik x 5 versi koreksi bi-temporal
// ----------------------------------------------------------------

const VERBS: &[&str] = &[
    "buka",
    "tutup",
    "atur",
    "pilih",
    "simpan",
    "kirim",
    "putar",
    "tampilkan",
];
const OBJECTS: &[&str] = &[
    "folder laporan",
    "aplikasi catatan",
    "jendela peramban",
    "volume suara",
    "kecerahan layar",
    "daftar putar musik",
    "jadwal pengingat",
    "berkas cadangan",
    "halaman dokumen",
    "panel pengaturan",
    "kamera rapat",
    "mikrofon utama",
    "papan klip",
    "unduhan terbaru",
    "kotak masuk",
    "kalender kerja",
    "peta perjalanan",
    "galeri foto",
    "terminal perintah",
    "editor teks",
    "pemutar video",
    "pengelola berkas",
    "jaringan nirkabel",
    "mode malam",
    "tangkapan layar",
];
const VALUES: &[&str] = &[
    "pilihan pertama",
    "pilihan kedua",
    "pilihan ketiga",
    "pilihan keempat",
    "pilihan kelima",
];

#[test]
fn benchmark_koreksi_bitemporal_200_topik() {
    let mut store = LearnStore::new();
    let mut cases = 0usize;
    let mut exact = 0usize;
    let mut stale_leaks = 0usize;

    let keys: Vec<String> = VERBS
        .iter()
        .flat_map(|v| OBJECTS.iter().map(move |o| format!("{v} {o}")))
        .collect();
    assert_eq!(keys.len(), 200);

    // 200 topik x 5 versi; versi v berlaku+tercatat hari 2v.
    for key in &keys {
        for (v, value) in VALUES.iter().enumerate() {
            let wrong = if v == 0 {
                "cara lama bawaan".to_string()
            } else {
                format!("pakai {} untuk {}", VALUES[v - 1], key)
            };
            store
                .record_correction(
                    key,
                    &wrong,
                    &format!("pakai {value} untuk {key}"),
                    day(2 * v as i64),
                    day(2 * v as i64),
                    "suara",
                )
                .unwrap();
            cases += 1;
        }
    }
    assert_eq!(store.episodes().len(), 1000);
    assert_eq!(store.rules().len(), 1000);

    for key in &keys {
        // Tepat di tiap interval valid, diketahui sesudah semua
        // koreksi tercatat (kueri historis).
        for (v, value) in VALUES.iter().enumerate() {
            let rule = store
                .active_rule(key, day(2 * v as i64 + 1), day(30))
                .unwrap_or_else(|| panic!("tidak ada aturan {key} versi {v}"));
            cases += 1;
            if rule.directive == format!("pakai {value} untuk {key}") {
                exact += 1;
            }
            // Provenans: episode asal menempel, rantai supersedes.
            assert_eq!(rule.episode_ids.len(), 1);
            if v == 0 {
                assert!(rule.supersedes.is_none());
            } else {
                assert!(rule.supersedes.is_some());
            }
            cases += 2;
        }
        // Anti kebocoran waktu: sehari sebelum versi v tercatat,
        // jawaban untuk waktu valid versi v adalah versi v-1.
        for v in 1..VALUES.len() {
            let rule = store
                .active_rule(key, day(2 * v as i64 + 1), day(2 * v as i64 - 1))
                .unwrap();
            cases += 1;
            assert_eq!(
                rule.directive,
                format!("pakai {} untuk {}", VALUES[v - 1], key),
                "kebocoran waktu {key} versi {v}"
            );
        }
        // Sebelum koreksi pertama tercatat: tidak ada aturan.
        assert!(store.active_rule(key, day(1), day(-1)).is_none());
        cases += 1;
        // Stale: pada hari 30 hanya versi kelima yang aktif;
        // empat versi lama tidak boleh bocor sebagai aktif.
        let history = store.history(key);
        assert_eq!(history.len(), 5);
        cases += 1;
        for (v, rule) in history.iter().enumerate() {
            cases += 1;
            if v < 4 {
                assert!(rule.invalidated_at.is_some());
                assert_eq!(rule.valid_until, Some(day(2 * (v as i64 + 1))));
                if rule.is_active_at(day(30), day(30)) {
                    stale_leaks += 1;
                }
            } else {
                assert!(rule.invalidated_at.is_none());
                assert!(rule.is_active_at(day(30), day(30)));
            }
        }
    }

    eprintln!(
        "BENCH koreksi: topik=200 episode=1000 tepat={exact}/1000 stale_bocor={stale_leaks} kasus={cases}"
    );
    assert_eq!(exact, 1000);
    assert_eq!(stale_leaks, 0);
}

#[test]
fn koreksi_aba_dan_sama_persis() {
    let mut cases = 0usize;
    // A -> B -> A untuk 100 topik: aturan A kedua adalah aturan
    // baru (id berbeda), riwayat 3, aktif akhir A.
    for (i, key) in VERBS
        .iter()
        .flat_map(|v| OBJECTS.iter().map(move |o| format!("{v} {o}")))
        .take(100)
        .enumerate()
    {
        let mut store = LearnStore::new();
        let a = format!("mode alfa nomor {i}");
        let b = format!("mode beta nomor {i}");
        let id1 = store
            .record_correction(&key, "awal", &a, day(0), day(0), "ketik")
            .unwrap();
        let id2 = store
            .record_correction(&key, &a, &b, day(1), day(1), "ketik")
            .unwrap();
        let id3 = store
            .record_correction(&key, &b, &a, day(2), day(2), "suara")
            .unwrap();
        assert!(id1 < id2 && id2 < id3);
        assert_eq!(store.history(&key).len(), 3);
        assert_eq!(
            store.active_rule(&key, day(3), day(3)).unwrap().directive,
            a
        );
        assert_eq!(
            store.active_rule(&key, day(1), day(3)).unwrap().directive,
            b
        );
        assert_eq!(
            store.active_rule(&key, day(0), day(3)).unwrap().directive,
            a
        );
        cases += 5;

        // Koreksi sama persis: tidak ada aturan baru, provenans
        // bertambah pada aturan aktif.
        let again = store
            .record_correction(&key, &b, &a, day(3), day(3), "suara")
            .unwrap();
        assert_eq!(again, id3);
        assert_eq!(store.history(&key).len(), 3);
        assert_eq!(
            store
                .active_rule(&key, day(3), day(3))
                .unwrap()
                .episode_ids
                .len(),
            2
        );
        cases += 3;
    }
    eprintln!("KASUS aba+sama: {cases}");
}

#[test]
fn rahasia_tidak_disimpan_learn() {
    let canaries = [
        "kata sandi wifi rumah adalah melati123",
        "password email saya kucing99",
        "kode otp 482910 untuk masuk",
        concat!("api", " key saya ", "sk", "-", "abc123"),
        concat!("token", ": abcdef123456"),
        "secret proyek jangan disebar",
        "pin: 135790",
        "bearer abcdefghijklmnopqrstuvwxyz",
        "kunci ghp_abcdefgh12345678",
        "-----begin private key-----",
        "nilai a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8",
    ];
    let mut cases = 0usize;
    for canary in canaries {
        let mut store = LearnStore::new();
        // Di field mana pun: kunci, wrong, correct, langkah skill.
        assert_eq!(
            store.record_correction(canary, "salah", "benar", day(0), day(0), "suara"),
            Err(LearnError::SecretRefused)
        );
        assert_eq!(
            store.record_correction("topik", canary, "benar", day(0), day(0), "suara"),
            Err(LearnError::SecretRefused)
        );
        assert_eq!(
            store.record_correction("topik", "salah", canary, day(0), day(0), "suara"),
            Err(LearnError::SecretRefused)
        );
        assert_eq!(
            store.record_skill_attempt("skill", &[canary], true, true, day(0)),
            Err(LearnError::SecretRefused)
        );
        assert!(store.episodes().is_empty() && store.rules().is_empty());
        cases += 5;
    }
    // Teks biasa yang mirip tetapi bukan rahasia tetap diterima.
    let mut store = LearnStore::new();
    for text in [
        "buka folder laporan mingguan",
        "atur volume ke tingkat 40",
        "putar lagu favorit ibu",
        "jadwal rapat pukul 09.30",
    ] {
        assert!(store
            .record_correction(text, "cara lama", "cara baru", day(0), day(0), "suara")
            .is_ok());
        cases += 1;
    }
    eprintln!("KASUS rahasia learn: {cases}");
}

#[test]
fn skill_promosi_hanya_sukses_terverifikasi() {
    let mut cases = 0usize;
    // Kisi pola: sukses terverifikasi x gagal terverifikasi x
    // percobaan tanpa verifikasi. Promosi persis bila
    // sukses>=3 dan gagal<sukses (tanpa verifikasi tak dihitung).
    for successes in 0..=5u32 {
        for failures in 0..=3u32 {
            for unverified in 0..=3u32 {
                let mut store = LearnStore::new();
                let steps = ["buka aplikasi catatan", "klik tombol simpan"];
                for _ in 0..unverified {
                    store
                        .record_skill_attempt("simpan catatan", &steps, true, false, day(0))
                        .unwrap();
                }
                for _ in 0..failures {
                    store
                        .record_skill_attempt("simpan catatan", &steps, false, true, day(0))
                        .unwrap();
                }
                let mut promoted = false;
                for _ in 0..successes {
                    promoted = store
                        .record_skill_attempt("simpan catatan", &steps, true, true, day(1))
                        .unwrap();
                }
                // Urutan gagal-dulu: promosi tercapai pada sukses
                // ke-3 hanya bila saat itu gagal < 3; sesudah
                // promosi, kegagalan awal tidak mencabutnya.
                let expected = successes >= 3 && failures < successes;
                assert_eq!(
                    promoted, expected,
                    "s={successes} f={failures} u={unverified}"
                );
                assert_eq!(store.usable_skill("simpan catatan").is_some(), expected);
                if successes + failures + unverified == 0 {
                    assert!(store.skill("simpan catatan").is_none());
                } else {
                    let skill = store.skill("simpan catatan").unwrap();
                    assert_eq!(skill.verified_successes, successes);
                    assert_eq!(skill.verified_failures, failures);
                    assert_eq!(skill.unverified_attempts, unverified);
                }
                cases += 5;
            }
        }
    }
    // Langkah berubah = hitungan reset, promosi dicabut.
    for i in 0..50 {
        let mut store = LearnStore::new();
        let name = format!("skill varian {i}");
        let steps_a = [format!("langkah awal {i}"), "langkah akhir".to_string()];
        let refs_a: Vec<&str> = steps_a.iter().map(|s| s.as_str()).collect();
        for _ in 0..3 {
            store
                .record_skill_attempt(&name, &refs_a, true, true, day(0))
                .unwrap();
        }
        assert!(store.usable_skill(&name).is_some());
        let steps_b = [
            format!("langkah awal {i}"),
            "langkah akhir diubah".to_string(),
        ];
        let refs_b: Vec<&str> = steps_b.iter().map(|s| s.as_str()).collect();
        let promoted = store
            .record_skill_attempt(&name, &refs_b, true, true, day(1))
            .unwrap();
        assert!(!promoted);
        assert!(store.usable_skill(&name).is_none());
        assert_eq!(store.skill(&name).unwrap().verified_successes, 1);
        cases += 4;
    }
    eprintln!("KASUS skill: {cases}");
}

#[test]
fn miss_berulang_jadi_usulan_alias() {
    let phrases = [
        ("bukain laporan", "buka folder laporan"),
        ("nyalain musik", "putar daftar musik"),
        ("matiin layar", "tutup layar"),
        ("kecilin suara", "turunkan volume"),
        ("gedein tulisan", "perbesar huruf"),
        ("liat jadwal", "tampilkan kalender"),
        ("kirim ke ibu", "kirim pesan ibu"),
        ("fotoin layar", "tangkap layar"),
        ("bersihin unduhan", "hapus berkas unduhan"),
        ("ganti tema gelap", "aktifkan mode malam"),
    ];
    let mut cases = 0usize;
    for (phrase, intended) in phrases {
        for target in 1..=5u32 {
            let mut store = LearnStore::new();
            for _ in 0..target {
                store.record_miss(phrase, intended).unwrap();
            }
            let proposals = store.alias_proposals();
            if target >= learn::ALIAS_PROPOSAL_AFTER_MISSES {
                assert_eq!(proposals.len(), 1);
                assert_eq!(proposals[0].misses, target);
                assert_eq!(proposals[0].phrase, phrase);
            } else {
                assert!(proposals.is_empty());
            }
            cases += 2;
        }
    }
    // Frasa sama, maksud berbeda: dihitung terpisah.
    let mut store = LearnStore::new();
    for _ in 0..3 {
        store.record_miss("buka itu", "buka folder").unwrap();
        store.record_miss("buka itu", "buka aplikasi").unwrap();
    }
    assert_eq!(store.alias_proposals().len(), 2);
    cases += 1;
    eprintln!("KASUS miss/alias: {cases}");
}

// ----------------------------------------------------------------
// Semantic: tokenisasi, entitas, hashing
// ----------------------------------------------------------------

#[test]
fn tokenisasi_dan_entitas_variasi() {
    let mut cases = 0usize;
    // Tokenisasi: stopword hilang, tanda baca pemisah, huruf kecil.
    let samples: &[(&str, &[&str])] = &[
        ("Buka folder laporan!", &["buka", "folder", "laporan"]),
        ("Rapat dengan Budi dan Sari", &["rapat", "budi", "sari"]),
        ("The quick brown fox", &["quick", "brown", "fox"]),
        (
            "jadwal: Senin, 09.30 WIB",
            &["jadwal", "senin", "09", "30", "wib"],
        ),
        ("e-mail untuk ibu", &["e", "mail", "ibu"]),
        ("", &[]),
        ("yang dan di ke dari", &[]),
    ];
    for (text, expected) in samples {
        assert_eq!(semantic::tokenize(text), *expected, "{text}");
        cases += 1;
    }
    // Entitas: nama kapital berurutan, angka, kutipan, singkatan.
    let entity_samples: &[(&str, &[&str])] = &[
        ("rapat dengan Budi Santoso besok", &["Budi Santoso"]),
        (
            "kirim berkas ke Sari Wulandari dan Andi",
            &["Sari Wulandari", "Andi"],
        ),
        ("anggaran Rp 2500000 untuk acara", &["2500000"]),
        ("berkas \"laporan akhir\" di folder", &["laporan akhir"]),
        ("server API utama lambat", &["API"]),
        ("pukul 09.30 rapat dimulai", &["09.30"]),
        ("tidak ada entitas di sini", &[]),
    ];
    for (text, expected) in entity_samples {
        assert_eq!(semantic::extract_entities(text), *expected, "{text}");
        cases += 1;
    }
    // Nama kota/orang kombinatorial selalu tertangkap utuh.
    let first = [
        "Budi", "Sari", "Andi", "Dewi", "Rudi", "Maya", "Agus", "Rina",
    ];
    let last = ["Santoso", "Wulandari", "Pratama", "Saputra", "Nugroho"];
    for f in first {
        for l in last {
            let text = format!("titip pesan untuk {f} {l} nanti sore");
            let entities = semantic::extract_entities(&text);
            assert_eq!(entities, vec![format!("{f} {l}")]);
            cases += 1;
        }
    }
    // Hashing deterministik, cosine diri = 1, typo lebih dekat
    // daripada kata tak berhubungan.
    let words = [
        "laporan",
        "jadwal",
        "musik",
        "folder",
        "rapat",
        "belanja",
        "perjalanan",
        "kesehatan",
        "sekolah",
        "pekerjaan",
        "keluarga",
        "keuangan",
    ];
    for word in words {
        let v1 = semantic::hash_vector(word);
        let v2 = semantic::hash_vector(word);
        assert_eq!(v1, v2);
        assert!((semantic::cosine(&v1, &v1) - 1.0).abs() < 1e-9);
        cases += 2;
    }
    let typo_pairs = [
        ("laporan mingguan", "laporna mingguan"),
        ("jadwal rapat senin", "jadwal rapat senim"),
        ("daftar belanja dapur", "daftar belanja daput"),
        ("tiket perjalanan kereta", "tiket perjalanan keretta"),
        ("catatan kesehatan ibu", "catatan kesehatan ibi"),
    ];
    for (good, typo) in typo_pairs {
        let q = semantic::hash_vector(good);
        let near = semantic::cosine(&q, &semantic::hash_vector(typo));
        let far = semantic::cosine(&q, &semantic::hash_vector("resep masakan pedas gurih"));
        assert!(near > far, "{good}: typo {near} vs jauh {far}");
        assert!(near > 0.5);
        cases += 2;
    }
    eprintln!("KASUS token/entitas/hash: {cases}");
}

// ----------------------------------------------------------------
// Semantic: operasi ADD/UPDATE/DELETE/NOOP + rahasia
// ----------------------------------------------------------------

#[test]
fn operasi_memori_mem0() {
    let mut cases = 0usize;
    let mut store = SemanticStore::new();
    let (op, id1) = store
        .upsert("Budi Santoso tinggal di Semarang", Tier::Recall, day(0))
        .unwrap();
    assert_eq!(op, MemoryOp::Add);
    cases += 1;
    // Duplikat persis dan duplikat dekat -> NOOP, id sama.
    for dup in [
        "Budi Santoso tinggal di Semarang",
        "budi santoso tinggal di semarang",
        "Budi Santoso tinggal di Semarang.",
    ] {
        let (op, id) = store.upsert(dup, Tier::Recall, day(1)).unwrap();
        assert_eq!((op, id), (MemoryOp::Noop, id1), "{dup}");
        cases += 1;
    }
    // Fakta baru entitas sama -> UPDATE id sama, teks terganti.
    let (op, id) = store
        .upsert(
            "Budi Santoso tinggal di Yogyakarta sekarang",
            Tier::Recall,
            day(2),
        )
        .unwrap();
    assert_eq!((op, id), (MemoryOp::Update, id1));
    assert!(store.items()[0].text.contains("Yogyakarta"));
    assert_eq!(store.items()[0].created_at, day(0));
    cases += 3;
    // Topik lain -> ADD.
    let (op, id2) = store
        .upsert("resep rendang memakai santan kental", Tier::Recall, day(2))
        .unwrap();
    assert_eq!(op, MemoryOp::Add);
    assert_ne!(id2, id1);
    cases += 2;
    // DELETE lalu DELETE lagi -> Delete, Noop.
    assert_eq!(store.delete(id2), MemoryOp::Delete);
    assert_eq!(store.delete(id2), MemoryOp::Noop);
    assert_eq!(store.len(), 1);
    cases += 3;
    // Rahasia ditolak, tidak masuk dan tidak terambil.
    for canary in [
        "kata sandi wifi melati123",
        "password akun kucing99",
        "api key abc123", // gitleaks:allow (canary uji palsu)
        "kode otp 482910",
    ] {
        assert_eq!(
            store.upsert(canary, Tier::Core, day(3)),
            Err(SemanticError::SecretRefused)
        );
        cases += 1;
    }
    assert_eq!(store.len(), 1);
    let hits = store.search("wifi melati", 5, day(4));
    assert!(hits.iter().all(|h| !h.text.contains("melati")));
    cases += 2;
    eprintln!("KASUS operasi memori: {cases}");
}

// ----------------------------------------------------------------
// Semantic: benchmark recall lintas hari + token turun
// ----------------------------------------------------------------

const DOMAINS: &[(&str, &[&str])] = &[
    ("rapat", &["agenda", "notulen", "presentasi", "keputusan"]),
    ("belanja", &["beras", "minyak", "sayuran", "daging"]),
    ("perjalanan", &["tiket", "kereta", "hotel", "koper"]),
    ("kesehatan", &["dokter", "vitamin", "olahraga", "tidur"]),
    ("sekolah", &["pelajaran", "guru", "tugas", "ujian"]),
    (
        "keuangan",
        &["tabungan", "anggaran", "tagihan", "investasi"],
    ),
    ("keluarga", &["ibu", "ayah", "adik", "nenek"]),
    ("pekerjaan", &["proyek", "klien", "tenggat", "laporan"]),
    ("musik", &["gitar", "piano", "lagu", "konser"]),
    ("kebun", &["bibit", "pupuk", "panen", "siram"]),
];
const PLACES: &[&str] = &[
    "Semarang",
    "Yogyakarta",
    "Surabaya",
    "Bandung",
    "Jakarta",
    "Malang",
    "Solo",
    "Bogor",
    "Depok",
    "Bekasi",
];

fn build_corpus(store: &mut SemanticStore, per_domain: usize) -> Vec<(String, String)> {
    // Mengembalikan (teks dokumen, kueri parafrasa) per dokumen.
    let mut docs = Vec::new();
    let mut n = 0usize;
    for (domain, keywords) in DOMAINS {
        for i in 0..per_domain {
            let kw1 = keywords[i % keywords.len()];
            let kw2 = keywords[(i + 1) % keywords.len()];
            let place = PLACES[(n + i) % PLACES.len()];
            let marker = format!("penanda{}{}", domain, i);
            let text = format!(
                "catatan {domain} {marker}: {kw1} dan {kw2} dibahas di {place} sesi {}",
                i + 1
            );
            // Tersebar hari 1..7.
            let at = day(1 + (n % 7) as i64);
            store.upsert(&text, Tier::Recall, at).unwrap();
            // Kueri parafrasa: urutan dibalik, kata pengisi lain,
            // penanda unik tetap ada seperti ingatan manusia.
            let query = format!("{kw2} {marker} {kw1} {place}");
            docs.push((text, query));
            n += 1;
        }
    }
    docs
}

#[test]
fn benchmark_recall_lintas_hari_dan_token() {
    let mut store = SemanticStore::new();
    let docs = build_corpus(&mut store, 30); // 300 dokumen
    assert_eq!(docs.len(), 300);
    assert_eq!(
        store.len(),
        300,
        "dokumen berbeda tidak boleh tergabung diam-diam"
    );
    let mut cases = 0usize;

    // Recall@5 pada hari ke-8 untuk dokumen hari 1..7.
    let mut recall_hits = 0usize;
    for (text, query) in &docs {
        let hits = store.search(query, 5, day(8));
        cases += 1;
        if hits.iter().any(|h| &h.text == text) {
            recall_hits += 1;
        }
    }
    // Tanpa kebocoran waktu: sebelum hari 1 tidak ada hasil;
    // pada hari 1 hanya dokumen hari 1 yang terlihat.
    assert!(store.search("catatan rapat", 5, day(0)).is_empty());
    cases += 1;
    let day1_hits = store.search("catatan", 64, day(1));
    assert!(!day1_hits.is_empty());
    cases += 1;

    // Token: paket konteks anggaran 120 token vs tuang semua.
    let full = store.full_dump_tokens();
    let mut pack_total = 0usize;
    let mut pack_contains = 0usize;
    let sampled = &docs[..50];
    for (text, query) in sampled {
        let (pack, used, _ids) = store.context_pack(query, 120, day(8));
        assert!(used <= 120);
        pack_total += used;
        if pack.contains(text.as_str()) {
            pack_contains += 1;
        }
        cases += 2;
    }
    let avg_pack = pack_total as f64 / sampled.len() as f64;
    let reduction = 100.0 * (1.0 - avg_pack / full as f64);
    eprintln!(
        "BENCH recall@5 lintas hari: {recall_hits}/300 token_penuh={full} token_paket_rata={avg_pack:.1} turun={reduction:.1}% paket_memuat_target={pack_contains}/50 kasus={cases}"
    );
    assert!(recall_hits >= 285, "recall@5 {recall_hits}/300");
    assert!(reduction >= 90.0, "penurunan token {reduction:.1}%");
    assert!(
        pack_contains >= 45,
        "paket memuat target {pack_contains}/50"
    );
}

#[test]
fn pencarian_negatif_dan_peringkat() {
    // Kueri tak berhubungan tidak boleh mengalahkan yang relevan;
    // dokumen relevan harus peringkat 1 pada variasi kueri.
    let mut store = SemanticStore::new();
    let targets = [
        "jadwal rapat proyek bersama Budi Santoso senin pagi",
        "daftar belanja beras minyak sayuran untuk dapur",
        "tiket kereta ke Yogyakarta berangkat jumat malam",
        "resep rendang santan kental cabai merah",
        "tabungan pendidikan anak di bank syariah",
    ];
    for (i, text) in targets.iter().enumerate() {
        store.upsert(text, Tier::Recall, day(i as i64)).unwrap();
    }
    let queries: &[(&str, usize)] = &[
        ("rapat proyek Budi", 0),
        ("belanja beras dapur", 1),
        ("kereta Yogyakarta jumat", 2),
        ("rendang santan cabai", 3),
        ("tabungan pendidikan bank", 4),
        ("Budi Santoso senin", 0),
        ("minyak sayuran belanja", 1),
    ];
    let mut cases = 0usize;
    for (query, expected) in queries {
        let hits = store.search(query, 3, day(10));
        assert_eq!(hits[0].text, targets[*expected], "kueri {query}");
        // Pecahan skor terisi dan urut menurun.
        assert!(hits[0].bm25 > 0.0);
        for pair in hits.windows(2) {
            assert!(pair[0].score >= pair[1].score);
        }
        cases += 2;
    }
    // Kueri kosong/stopword saja: hasil kosong, bukan tebakan.
    assert!(store.search("", 5, day(10)).is_empty());
    assert!(store.search("yang dan di", 5, day(10)).is_empty());
    cases += 2;
    eprintln!("KASUS peringkat: {cases}");
}

// ----------------------------------------------------------------
// Semantic: konsolidasi kisi umur x akses x tingkat
// ----------------------------------------------------------------

#[test]
fn konsolidasi_kisi_tingkat() {
    let mut cases = 0usize;
    // Satu entri per toko agar kapasitas Core tidak ikut campur:
    // kisi tingkat x akses x hari menganggur.
    for tier in [Tier::Core, Tier::Recall, Tier::Archival] {
        for accesses in 0..=5u32 {
            for idle in [0i64, 10, 30, 31, 60, 90, 91, 180] {
                let mut store = SemanticStore::new();
                let (_, id) = store
                    .upsert("fakta tunggal untuk uji konsolidasi", tier, day(0))
                    .unwrap();
                // Naikkan akses lewat pencarian pada hari 0.
                for _ in 0..accesses {
                    store.search("fakta tunggal konsolidasi", 1, day(0));
                }
                let report = store.consolidate(day(idle));
                let item = &store.items()[0];
                assert_eq!(item.id, id);
                let expected = match tier {
                    Tier::Core if idle > semantic::CORE_STALE_DAYS => Tier::Recall,
                    Tier::Recall if accesses >= semantic::PROMOTE_MIN_ACCESSES => Tier::Core,
                    Tier::Recall if accesses == 0 && idle > semantic::RECALL_ARCHIVE_DAYS => {
                        Tier::Archival
                    }
                    other => other,
                };
                assert_eq!(
                    item.tier, expected,
                    "tier={tier:?} akses={accesses} idle={idle}"
                );
                assert_eq!(
                    report.core_size + report.recall_size + report.archival_size,
                    1
                );
                cases += 3;
            }
        }
    }
    eprintln!("KASUS konsolidasi kisi: {cases}");
}

#[test]
fn konsolidasi_dedupe_dan_kapasitas_core() {
    let mut cases = 0usize;
    // Dedupe: sisipkan lewat upsert memang NOOP, jadi uji dedupe
    // konsolidasi memakai entri mirip yang lolos sebagai ADD
    // karena entitas berbeda tetapi isi nyaris sama.
    let mut store = SemanticStore::new();
    let base = "pengingat minum vitamin setiap pagi hari sebelum sarapan";
    // Cari varian nyata dengan cosine di pita dedupe konsolidasi
    // [0.85, 0.92): lolos ADD saat sisip, dibuang saat tidur.
    let suffixes = [
        "bersama keluarga besar",
        "di teras rumah sambil membaca koran",
        "lalu jalan santai keliling kompleks perumahan",
        "kemudian memeriksa jadwal kegiatan mingguan",
        "sambil mendengarkan siaran radio pagi",
    ];
    let variant = suffixes
        .iter()
        .map(|suffix| format!("{base} {suffix}"))
        .find(|candidate| {
            let sim = semantic::cosine(
                &semantic::hash_vector(base),
                &semantic::hash_vector(candidate),
            );
            (semantic::CONSOLIDATE_DEDUPE_COSINE..semantic::DUPLICATE_COSINE).contains(&sim)
        })
        .expect("ada varian di pita dedupe");
    store.upsert(base, Tier::Recall, day(0)).unwrap();
    store.upsert(&variant, Tier::Recall, day(0)).unwrap();
    let before = store.len();
    let report = store.consolidate(day(1));
    eprintln!(
        "dedupe: sebelum={before} sesudah={} dibuang={}",
        store.len(),
        report.duplicates_removed
    );
    assert_eq!(before, 2, "pasangan mirip harus lolos sebagai ADD dulu");
    assert_eq!(report.duplicates_removed, 1);
    assert_eq!(store.len(), 1);
    cases += 1;

    // Kapasitas Core: 60 entri Recall sering diakses -> semua
    // promosi lalu dipangkas ke CORE_CAPACITY.
    let mut store = SemanticStore::new();
    for i in 0..60 {
        let text = format!("fakta penting nomor {i} tentang topik{i} khusus{i}");
        store.upsert(&text, Tier::Recall, day(0)).unwrap();
    }
    for i in 0..60 {
        for _ in 0..3 {
            store.search(&format!("topik{i} khusus{i}"), 1, day(1));
        }
    }
    let report = store.consolidate(day(2));
    assert_eq!(report.core_size, semantic::CORE_CAPACITY);
    assert_eq!(
        report.core_size + report.recall_size + report.archival_size,
        store.len()
    );
    cases += 2;
    eprintln!(
        "KASUS dedupe+kapasitas: {cases} core={} recall={}",
        report.core_size, report.recall_size
    );
}
