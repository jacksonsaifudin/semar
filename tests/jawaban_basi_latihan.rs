//! Regresi jawaban basi antarpertanyaan berurutan.
//!
//! Akar yang dijaga: contoh hasil distilasi/semantik yang
//! subjeknya berbeda tidak boleh menjawab pertanyaan
//! pengetahuan/hitung/bahasa yang intentnya jelas hanya
//! karena bingkai pertanyaannya mirip ("... di Indonesia
//! apa", "bahasa Inggrisnya ... apa"). Pasangan pertanyaan
//! berurutan di bawah menanam cache/contoh pertanyaan
//! pertama, lalu pertanyaan kedua wajib dijawab subjeknya
//! sendiri (atau jujur belum tahu), tidak pernah mengulang
//! jawaban/langkah pertanyaan sebelumnya.

use std::collections::BTreeSet;

use semar::distilasi::ContohDistilasi;
use semar::otak_lokal::{tafsir, BelajarView, Tafsiran};

fn apps() -> BTreeSet<String> {
    ["chrome".to_string(), "firefox".to_string()]
        .into_iter()
        .collect()
}

/// Cache/contoh basi: satu contoh distilasi pertanyaan lama
/// dengan langkah penanda yang mudah dikenali bila terulang.
fn belajar_dengan_contoh(kunci: &str, langkah: &str) -> BelajarView {
    BelajarView {
        contoh: vec![ContohDistilasi {
            kunci: kunci.to_string(),
            langkah: vec![langkah.to_string()],
            nama_skill: kunci.to_string(),
            app_asal: None,
            angka_asal: None,
        }],
        ..BelajarView::default()
    }
}

fn teks_hasil(t: &Option<Tafsiran>) -> String {
    match t {
        Some(t) => format!(
            "{} {}",
            t.jawaban.clone().unwrap_or_default(),
            t.langkah.join(" ")
        )
        .to_ascii_lowercase(),
        None => String::new(),
    }
}

#[test]
fn gunung_tertinggi_tidak_mengulang_sungai_kapuas() {
    let belajar =
        belajar_dengan_contoh("sungai terpanjang di indonesia apa", "catat sungai kapuas");
    // Pertanyaan pertama memang subjek contoh itu.
    let pertama = tafsir("sungai terpanjang di indonesia apa", &apps(), &belajar);
    assert!(
        teks_hasil(&pertama).contains("kapuas"),
        "contoh subjek sama tetap boleh dipakai: {pertama:?}"
    );
    // Pertanyaan berikutnya subjeknya gunung, bukan sungai:
    // jawaban pengetahuan subjeknya sendiri yang wajib keluar.
    let kedua = tafsir("gunung tertinggi di indonesia apa", &apps(), &belajar);
    let hasil = teks_hasil(&kedua);
    assert!(
        !hasil.contains("kapuas") && !hasil.contains("sungai"),
        "jawaban basi sungai terulang untuk gunung: {kedua:?}"
    );
    assert!(
        hasil.contains("puncak jaya"),
        "gunung tertinggi dijawab subjeknya sendiri: {kedua:?}"
    );
}

#[test]
fn kemarin_dan_hari_ini_tidak_mengulang_besok_tomorrow() {
    let belajar = belajar_dengan_contoh("besok bahasa inggrisnya apa", "catat tomorrow");
    let pertama = tafsir("besok bahasa inggrisnya apa", &apps(), &belajar);
    assert!(
        teks_hasil(&pertama).contains("tomorrow"),
        "pertanyaan besok memang tomorrow: {pertama:?}"
    );
    for (pertanyaan, wajib) in [
        ("kemarin bahasa inggrisnya apa", "yesterday"),
        ("hari ini bahasa inggrisnya apa", "today"),
    ] {
        let hasil_t = tafsir(pertanyaan, &apps(), &belajar);
        let hasil = teks_hasil(&hasil_t);
        assert!(
            hasil.contains(wajib),
            "{pertanyaan} wajib {wajib}: {hasil_t:?}"
        );
        assert!(
            !hasil.contains("catat tomorrow"),
            "{pertanyaan} mengulang langkah basi besok: {hasil_t:?}"
        );
    }
}

#[test]
fn past_tense_go_tidak_mengulang_tomorrow() {
    let belajar = belajar_dengan_contoh("besok bahasa inggrisnya apa", "catat tomorrow");
    let _pertama = tafsir("besok bahasa inggrisnya apa", &apps(), &belajar);
    let kedua = tafsir("past tense bahasa inggris dari go apa", &apps(), &belajar);
    let hasil = teks_hasil(&kedua);
    assert!(
        !hasil.contains("tomorrow"),
        "past tense go mengulang tomorrow basi: {kedua:?}"
    );
}

#[test]
fn subjek_negara_beda_tidak_mengulang_contoh_lama() {
    let belajar = belajar_dengan_contoh("ibukota jepang apa", "catat tokyo");
    let _pertama = tafsir("ibukota jepang apa", &apps(), &belajar);
    let kedua = tafsir("ibukota korea selatan apa", &apps(), &belajar);
    let hasil = teks_hasil(&kedua);
    assert!(
        !hasil.contains("tokyo"),
        "ibukota Korea Selatan mengulang Tokyo basi: {kedua:?}"
    );
    assert!(
        hasil.contains("seoul"),
        "ibukota Korea Selatan dijawab subjeknya sendiri: {kedua:?}"
    );
}

#[test]
fn hitung_beda_operasi_tidak_mengulang_hasil_lama() {
    let belajar = belajar_dengan_contoh("berapa 12 tambah 7", "catat 19");
    let _pertama = tafsir("berapa 12 tambah 7", &apps(), &belajar);
    let kedua = tafsir("berapa 12 kali 7", &apps(), &belajar);
    let hasil = teks_hasil(&kedua);
    assert!(
        hasil.contains("84"),
        "12 kali 7 wajib 84, bukan hasil tambah lama: {kedua:?}"
    );
    assert!(
        !hasil.contains("catat 19"),
        "hitung beda operasi mengulang langkah basi: {kedua:?}"
    );
}

#[test]
fn alias_basi_subjek_beda_ditolak() {
    // Alias persis yang maksudnya menunjuk pertanyaan subjek
    // lain (cache basi berbentuk alias) tidak boleh menjawab
    // pertanyaan pengetahuan yang jelas subjeknya.
    let belajar = BelajarView {
        alias_usulan: vec![(
            "gunung tertinggi di indonesia apa".to_string(),
            "sungai terpanjang di indonesia apa".to_string(),
        )],
        ..BelajarView::default()
    };
    let hasil_t = tafsir("gunung tertinggi di indonesia apa", &apps(), &belajar);
    let hasil = teks_hasil(&hasil_t);
    assert!(
        !hasil.contains("kapuas") && !hasil.contains("sungai"),
        "alias basi sungai menjawab pertanyaan gunung: {hasil_t:?}"
    );
    assert!(
        hasil.contains("puncak jaya"),
        "pertanyaan gunung dijawab subjeknya sendiri: {hasil_t:?}"
    );
}

#[test]
fn pola_entitas_beda_tidak_kena_cache_lama() {
    // Ibu kota / mata uang / terbesar / berasal daerah:
    // kunci cache wajib intent+entitas persis. Entitas beda
    // tidak boleh kena jawaban canned pertanyaan sebelumnya;
    // yang tidak ada di basis lokal diteruskan (None/jujur),
    // bukan diisi jawaban entitas lama.
    let pasangan: &[(&str, &str, &str, &str, Option<&str>)] = &[
        (
            "ibu kota jepang apa",
            "catat tokyo",
            "ibu kota australia apa",
            "tokyo",
            Some("canberra"),
        ),
        (
            "mata uang jepang apa",
            "catat yen",
            "mata uang korea selatan apa",
            "yen",
            Some("won"),
        ),
        (
            "pulau terbesar di indonesia apa",
            "catat kalimantan",
            "suku terbesar di indonesia apa",
            "kalimantan",
            Some("jawa"),
        ),
        (
            "rendang berasal dari daerah mana",
            "catat padang",
            "pempek berasal dari daerah mana",
            "padang",
            None,
        ),
    ];
    for (pertama_q, langkah_basi, kedua_q, basi, wajib) in pasangan {
        let belajar = belajar_dengan_contoh(pertama_q, langkah_basi);
        let _pertama = tafsir(pertama_q, &apps(), &belajar);
        let kedua = tafsir(kedua_q, &apps(), &belajar);
        let hasil = teks_hasil(&kedua);
        assert!(
            !hasil.contains(basi),
            "{kedua_q} mengulang jawaban basi {basi}: {kedua:?}"
        );
        if let Some(wajib) = wajib {
            assert!(
                hasil.contains(wajib),
                "{kedua_q} wajib dijawab entitasnya sendiri ({wajib}): {kedua:?}"
            );
        }
    }
}

#[test]
fn pencarian_semantik_entitas_beda_ditolak() {
    use semar::semantic::{SemanticStore, Tier};
    let mut toko = SemanticStore::new();
    toko.upsert("contoh ibu kota jepang apa: tokyo", Tier::Recall, 100)
        .unwrap();
    toko.upsert("contoh mata uang jepang apa: yen", Tier::Recall, 101)
        .unwrap();
    for kueri in ["ibu kota australia apa", "mata uang korea selatan apa"] {
        let hits = toko.search(kueri, 5, 200);
        assert!(
            hits.iter()
                .all(|h| !h.text.contains("tokyo") && !h.text.contains("yen")),
            "pencarian semantik {kueri} mengembalikan entitas lama: {hits:?}"
        );
    }
    // Entitas yang sama tetap ketemu.
    let hits = toko.search("ibu kota jepang apa", 5, 200);
    assert!(
        hits.iter().any(|h| h.text.contains("tokyo")),
        "entitas sama tetap terambil: {hits:?}"
    );
}

#[test]
fn episode_serupa_entitas_beda_ditolak() {
    use semar::learn::{HasilEpisode, LearnStore, MasukanEpisodePerintah, SumberEpisode};
    let mut toko = LearnStore::new();
    toko.catat_episode_perintah(
        MasukanEpisodePerintah {
            recorded_at: 100,
            source: SumberEpisode::Guru,
            utterance_masked: "ibu kota jepang apa".to_string(),
            intent: "pengetahuan".to_string(),
            slots_hash: String::new(),
            canonical_steps: vec!["catat tokyo".to_string()],
            outcome: HasilEpisode::SuksesTerverifikasi,
            confidence: 90,
            latency_ms: 0,
            supersedes: None,
            slot_opsional: None,
            terlindungi: false,
        },
        100,
    )
    .unwrap();
    assert!(
        toko.episode_serupa("ibu kota australia apa", 5).is_empty(),
        "episode ibu kota Jepang tidak boleh serupa untuk Australia"
    );
    assert_eq!(toko.episode_serupa("ibu kota jepang apa", 5).len(), 1);
}

#[test]
fn contoh_perintah_subjek_sama_tetap_jalan() {
    // Penjaga subjek tidak boleh mematikan contoh perintah
    // yang memang subjeknya sama (parafrase perintah nyata).
    let belajar = belajar_dengan_contoh("suaranya kekencangan", "kecilkan volume");
    let hasil = tafsir("suaranya terlalu keras", &apps(), &belajar);
    assert!(
        teks_hasil(&hasil).contains("kecilkan volume"),
        "parafrase perintah subjek sama tetap jalan: {hasil:?}"
    );
}
