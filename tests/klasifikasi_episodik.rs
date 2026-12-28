//! Tes fase otak lokal: lapis klasifikasi intent, memori
//! episodik termasker, dan perencana multi-langkah.
//! Frasa uji ditulis sendiri untuk tes ini.

use std::collections::BTreeSet;
use std::path::PathBuf;

use semar::bahasa::masker_slot_intent;
use semar::klasifikasi::{
    ambil_keputusan, gerbang_lolos, jumlah_intent, prediksi_teks_termasker, tafsir_klasifikasi,
    ukuran_model,
};
use semar::learn::{
    HasilEpisode, LearnStore, MasukanEpisodePerintah, SumberEpisode, MAX_EPISODE_PERINTAH_BYTES,
    TTL_EPISODE_PERINTAH_DETIK,
};
use semar::otak_lokal::{tafsir, BelajarView};
use semar::wave::WaveState;

fn apps() -> BTreeSet<String> {
    ["chrome", "firefox", "word", "notepad", "spotify"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[test]
fn model_tertanam_ringkas_57_intent() {
    assert_eq!(jumlah_intent(), 57);
    assert!(
        ukuran_model() < 200_000,
        "model sparse harus jauh di bawah 100 MB: {}",
        ukuran_model()
    );
}

#[test]
fn gerbang_keras_di_batasnya() {
    assert!(gerbang_lolos("buka_app", 0.80, 0.20));
    assert!(!gerbang_lolos("buka_app", 0.799, 0.50));
    assert!(!gerbang_lolos("buka_app", 0.95, 0.199));
    // Intent berisiko butuh 0,90.
    assert!(!gerbang_lolos("shutdown", 0.89, 0.50));
    assert!(gerbang_lolos("shutdown", 0.90, 0.20));
    assert!(!gerbang_lolos("hapus_berkas", 0.85, 0.80));
    assert!(!gerbang_lolos("privasi_mati", 0.85, 0.80));
    assert!(!gerbang_lolos("restart", 0.85, 0.80));
}

#[test]
fn masker_slot_menyembunyikan_nilai_slot() {
    let apps = apps();
    assert_eq!(
        masker_slot_intent("bukain chrome dong", &apps),
        "bukain slotapp dong"
    );
    assert_eq!(
        masker_slot_intent("ingatkan saya 10 menit lagi untuk minum obat", &apps),
        "ingatkan saya slotangka lagi untuk slotteks"
    );
    assert_eq!(
        masker_slot_intent("ganti nama laporan.pdf menjadi arsip.pdf", &apps),
        "ganti nama slotpath menjadi slotpath"
    );
    assert_eq!(
        masker_slot_intent("catat beli susu besok pagi", &apps),
        "catat slotteks"
    );
    assert_eq!(
        masker_slot_intent("cari berkas laporan keuangan", &apps),
        "cari berkas slotkueri"
    );
    assert_eq!(masker_slot_intent("tekan ctrl c", &apps), "tekan slotcombo");
    assert_eq!(
        masker_slot_intent("buka folder dokumen", &apps),
        "buka folder slotfolder"
    );
    assert_eq!(
        masker_slot_intent("atur volume ke empat puluh persen", &apps),
        "atur volume ke slotangka"
    );
}

#[test]
fn klasifikasi_lolos_gerbang_dengan_slot_simbolik() {
    let apps = apps();
    let _ = ambil_keputusan();
    let hasil = tafsir_klasifikasi("chrome dibuka ya", &apps, &[]).expect("buka_app lolos");
    assert_eq!(hasil.intent, "buka_app");
    assert_eq!(hasil.langkah, vec!["buka chrome".to_string()]);

    let hasil = tafsir_klasifikasi("ganti nama laporan.pdf menjadi arsip.pdf", &apps, &[])
        .expect("ganti_nama lolos");
    assert_eq!(
        hasil.langkah,
        vec!["ganti nama laporan.pdf menjadi arsip.pdf".to_string()]
    );

    let hasil = tafsir_klasifikasi("brightness 60", &apps, &[]).expect("kecerahan_set lolos");
    assert_eq!(
        hasil.langkah,
        vec!["atur kecerahan layar ke 60 persen".to_string()]
    );

    // Keputusan audit tercatat tanpa isi perintah.
    let keputusan = ambil_keputusan();
    assert_eq!(keputusan.len(), 3);
    assert!(keputusan.iter().all(|k| k.diterima));
    assert!(keputusan
        .iter()
        .all(|k| !k.baris_audit().contains("chrome") && !k.baris_audit().contains("laporan")));
}

#[test]
fn klasifikasi_di_bawah_gerbang_tidak_mengeksekusi() {
    let apps = apps();
    let _ = ambil_keputusan();
    // Di bawah ambang keyakinan: jatuh ke guru/jujur (None).
    assert!(tafsir_klasifikasi("bukain chrome dong", &apps, &[]).is_none());
    assert!(tafsir_klasifikasi("xyzzy plugh frobnicate", &apps, &[]).is_none());
    // Berisiko di bawah 0,90 tidak lahir dari klasifikasi.
    assert!(tafsir_klasifikasi("matikan laptop sekarang", &apps, &[]).is_none());
    assert!(tafsir_klasifikasi("hapus berkas laporan.pdf", &apps, &[]).is_none());
    // Bukan perintah tidak dieksekusi.
    assert!(tafsir_klasifikasi("aku lagi capek banget", &apps, &[]).is_none());
    let keputusan = ambil_keputusan();
    assert_eq!(keputusan.len(), 5);
    assert!(keputusan.iter().all(|k| !k.diterima));
}

#[test]
fn klasifikasi_negasi_dituruti_bukan_dibalik() {
    let apps = apps();
    let hasil = tafsir_klasifikasi("jangan tutup chrome", &apps, &[]).expect("negasi dijawab");
    assert_eq!(hasil.intent, "negasi");
    assert!(hasil.langkah.is_empty());
}

#[test]
fn klasifikasi_slot_wajib_tidak_ditebak() {
    let apps = apps();
    // Aplikasi tidak terdaftar: slot wajib kosong, tidak jalan.
    assert!(tafsir_klasifikasi("brave dibuka ya", &apps, &[]).is_none());
    // Ganti nama satu path saja: antitesis/slot menolak.
    assert!(tafsir_klasifikasi("ganti nama laporan.pdf", &apps, &[]).is_none());
    // Prediksi mentah tetap tersedia untuk diagnosis.
    let prediksi = prediksi_teks_termasker("slotapp dibuka ya").expect("prediksi ada");
    assert_eq!(prediksi.intent, "buka_app");
    assert!(prediksi.keyakinan > 0.85);
}

#[test]
fn otak_lokal_memakai_klasifikasi_sesudah_pola_gagal() {
    let apps = apps();
    let kosong = BelajarView::default();
    // "brightness 60" tidak kena pola (persen telanjang),
    // lapis klasifikasi yang menyelamatkan.
    let hasil = tafsir("brightness 60", &apps, &kosong).expect("klasifikasi menyelamatkan");
    assert_eq!(hasil.sumber, "klasifikasi-lokal");
    assert_eq!(hasil.intent.as_deref(), Some("kecerahan_set"));
    assert_eq!(
        hasil.langkah,
        vec!["atur kecerahan layar ke 60 persen".to_string()]
    );
    assert_eq!(hasil.verifikasi.len(), 1);
    // Kalimat tak dikenal tetap buntu jujur (None ke guru).
    assert!(tafsir("xyzzy plugh frobnicate", &apps, &kosong).is_none());
}

fn masukan(
    ucapan: &str,
    intent: &str,
    outcome: HasilEpisode,
    at: i64,
    slot: Option<(String, String)>,
) -> MasukanEpisodePerintah {
    MasukanEpisodePerintah {
        recorded_at: at,
        source: SumberEpisode::Ketik,
        utterance_masked: ucapan.to_string(),
        intent: intent.to_string(),
        slots_hash: "abcd".to_string(),
        canonical_steps: vec!["atur volume ke slotangka".to_string()],
        outcome,
        confidence: 90,
        latency_ms: 3,
        supersedes: None,
        slot_opsional: slot,
        terlindungi: false,
    }
}

#[test]
fn episode_rahasia_ditolak_dan_ttl_fisik() {
    let mut toko = LearnStore::new();
    let rahasia = masukan(
        "catat slotteks password=rahasia123",
        "catat",
        HasilEpisode::SuksesTerverifikasi,
        1_000,
        None,
    );
    assert!(toko.catat_episode_perintah(rahasia, 1_000).is_err());
    assert!(toko.episode_perintah().is_empty());

    toko.catat_episode_perintah(
        masukan(
            "buka slotapp",
            "buka_app",
            HasilEpisode::SuksesTerverifikasi,
            1_000,
            None,
        ),
        1_000,
    )
    .unwrap();
    assert_eq!(toko.episode_perintah().len(), 1);
    // Lewat TTL 90 hari: terbuang fisik saat pencatatan berikut.
    let nanti = 1_000 + TTL_EPISODE_PERINTAH_DETIK + 1;
    toko.catat_episode_perintah(
        masukan(
            "tutup slotapp",
            "tutup_app",
            HasilEpisode::SuksesTerverifikasi,
            nanti,
            None,
        ),
        nanti,
    )
    .unwrap();
    assert_eq!(toko.episode_perintah().len(), 1);
    assert_eq!(toko.episode_perintah()[0].intent, "tutup_app");
    // Forget fisik terakhir.
    assert!(toko.lupakan_episode_perintah_terakhir());
    assert!(toko.episode_perintah().is_empty());
    assert!(!toko.lupakan_episode_perintah_terakhir());
}

#[test]
fn episode_preferensi_teramati_lima_sukses_tanpa_koreksi() {
    let mut toko = LearnStore::new();
    let slot = Some(("volume_persen".to_string(), "40".to_string()));
    for i in 0..4 {
        toko.catat_episode_perintah(
            masukan(
                "atur volume ke slotangka",
                "volume_set",
                HasilEpisode::SuksesTerverifikasi,
                1_000 + i,
                slot.clone(),
            ),
            1_000 + i,
        )
        .unwrap();
    }
    assert!(
        toko.preferensi_teramati().is_empty(),
        "4 sukses belum cukup"
    );
    toko.catat_episode_perintah(
        masukan(
            "atur volume ke slotangka",
            "volume_set",
            HasilEpisode::SuksesTerverifikasi,
            1_010,
            slot.clone(),
        ),
        1_010,
    )
    .unwrap();
    assert_eq!(
        toko.preferensi_teramati(),
        vec![("volume_persen".to_string(), "40".to_string(), 5)]
    );
    // Koreksi Bos mereset hitungan intent itu.
    toko.catat_episode_perintah(
        masukan(
            "atur volume ke slotangka",
            "volume_set",
            HasilEpisode::DikoreksiBos,
            1_020,
            None,
        ),
        1_020,
    )
    .unwrap();
    assert!(toko.preferensi_teramati().is_empty());
    // Slot opsional di luar daftar putih ditolak.
    let jahat = masukan(
        "catat slotteks",
        "catat",
        HasilEpisode::SuksesTerverifikasi,
        1_030,
        Some(("teks_bebas".to_string(), "123".to_string())),
    );
    assert!(toko.catat_episode_perintah(jahat, 1_030).is_err());
}

#[test]
fn episode_contoh_negatif_meluruh_dan_ekspor_termasker() {
    let mut toko = LearnStore::new();
    toko.catat_episode_perintah(
        masukan(
            "buka slotapp",
            "buka_app",
            HasilEpisode::GagalEksekusi,
            1_000,
            None,
        ),
        1_000,
    )
    .unwrap();
    toko.catat_episode_perintah(
        masukan(
            "tutup slotapp",
            "tutup_app",
            HasilEpisode::SuksesTerverifikasi,
            1_001,
            None,
        ),
        1_001,
    )
    .unwrap();
    let negatif = toko.contoh_negatif_episode(1_002);
    assert_eq!(negatif, vec![("buka slotapp".to_string(), 1.0)]);
    let negatif_tua = toko.contoh_negatif_episode(1_000 + 40 * 24 * 3600);
    assert_eq!(negatif_tua[0].1, 0.5);
    // Ekspor latih hanya sukses + termasker.
    assert_eq!(
        toko.ekspor_latih_episode(),
        vec![("tutup slotapp".to_string(), "tutup_app".to_string())]
    );
    assert!(toko.ukuran_episode_perintah() <= MAX_EPISODE_PERINTAH_BYTES);
    // Retrieval serupa leksikal.
    let serupa = toko.episode_serupa("buka slotapp dong", 5);
    assert_eq!(serupa[0].intent, "buka_app");
}

#[test]
fn episode_penuh_membuang_sukses_tertua_bukan_terlindungi() {
    let mut toko = LearnStore::new();
    // Satu episode terlindungi besar + banyak sukses: batas
    // byte yang menekan, bukan jumlah.
    let mut terlindungi = masukan(
        &"kata ".repeat(90),
        "catat",
        HasilEpisode::DikoreksiBos,
        1_000,
        None,
    );
    terlindungi.terlindungi = true;
    toko.catat_episode_perintah(terlindungi, 1_000).unwrap();
    for i in 0..50 {
        let _ = toko.catat_episode_perintah(
            masukan(
                &format!("ucapan nomor {i} {}", "panjang ".repeat(60)),
                "catat",
                HasilEpisode::SuksesTerverifikasi,
                2_000 + i,
                None,
            ),
            2_000 + i,
        );
    }
    assert!(toko.ukuran_episode_perintah() <= MAX_EPISODE_PERINTAH_BYTES);
    assert!(
        toko.episode_perintah().iter().any(|e| e.terlindungi),
        "episode terlindungi tidak dibuang diam-diam"
    );
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-episodik-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn wave_episode_persist_forget_wipe() {
    let dir = temp_dir("persist");
    let apps = apps();
    {
        let mut wave = WaveState::with_persist_dir(&dir);
        assert!(wave.catat_episode_perintah(
            "catat beli susu besok",
            "catat",
            &["catat beli susu besok".to_string()],
            HasilEpisode::SuksesTerverifikasi,
            SumberEpisode::Ketik,
            90,
            5,
            &apps,
            1_700_000_000,
        ));
        assert_eq!(wave.jumlah_episode_perintah(), 1);
    }
    // Isi bebas tidak tertulis mentah di snapshot.
    let snapshot = std::fs::read_to_string(dir.join("learn.semar")).unwrap();
    assert!(!snapshot.contains("beli susu"), "teks bebas bocor ke disk");
    assert!(snapshot.contains("slotteks"));
    {
        let mut wave = WaveState::with_persist_dir(&dir);
        assert_eq!(wave.jumlah_episode_perintah(), 1, "episode pulih dari disk");
        assert!(wave.lupakan_episode_terakhir());
        assert_eq!(wave.jumlah_episode_perintah(), 0);
        wave.catat_episode_perintah(
            "buka chrome",
            "buka_app",
            &["buka chrome".to_string()],
            HasilEpisode::SuksesTerverifikasi,
            SumberEpisode::Ketik,
            92,
            5,
            &apps,
            1_700_000_100,
        );
        wave.wipe_memory_mirrors();
        assert_eq!(wave.jumlah_episode_perintah(), 0);
    }
    {
        let wave = WaveState::with_persist_dir(&dir);
        assert_eq!(wave.jumlah_episode_perintah(), 0, "wipe fisik di disk");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn episode_tidak_masuk_payload_guru() {
    let apps = apps();
    let mut wave = WaveState::new();
    wave.catat_episode_perintah(
        "catat penandaunikzqxwv",
        "catat",
        &["catat penandaunikzqxwv".to_string()],
        HasilEpisode::SuksesTerverifikasi,
        SumberEpisode::Ketik,
        90,
        5,
        &apps,
        1_700_000_000,
    );
    let request =
        semar::mandor::PlanRequest::new("tolong rapikan jendela kerja saya", &apps).unwrap();
    assert!(
        !request.to_json().contains("penandaunikzqxwv"),
        "episode bocor ke payload guru"
    );
}

#[test]
fn perencana_pecah_verifikasi_berhenti_jujur() {
    let segmen =
        semar::perencana::pecah_tujuan("buka chrome lalu kecilkan volume sekalian screenshot");
    assert_eq!(segmen.len(), 3);
    let rencana = semar::perencana::susun_rencana(&[
        "buka chrome".to_string(),
        "kecilkan volume".to_string(),
        "screenshot".to_string(),
    ])
    .unwrap();
    assert!(rencana.langkah[0].verifikasi.contains("chrome"));
    assert!(rencana.langkah[1].verifikasi.contains("volume"));
    // Langkah kedua gagal: ketiga tidak dijalankan.
    let mut dijalankan = Vec::new();
    let hasil = semar::perencana::jalankan_rencana(&rencana, |langkah| {
        dijalankan.push(langkah.perintah.clone());
        if langkah.perintah == "kecilkan volume" {
            Err("Gagal: volume tidak terbaca".to_string())
        } else {
            Ok(format!("ok {}", langkah.perintah))
        }
    });
    assert_eq!(dijalankan.len(), 2);
    assert_eq!(hasil.selesai.len(), 1);
    let ringkasan = hasil.ringkasan_gagal(3).unwrap();
    assert!(ringkasan.contains("Berhenti di langkah 2/3"));
    assert!(ringkasan.contains("tidak digulung"));
}

#[test]
fn otak_majemuk_sekalian_dan_segmen_gagal_utuh() {
    let apps = apps();
    let kosong = BelajarView::default();
    let hasil =
        tafsir("buka chrome sekalian kecilkan volume", &apps, &kosong).expect("majemuk sekalian");
    assert_eq!(hasil.langkah.len(), 2);
    assert_eq!(hasil.verifikasi.len(), 2);
    assert_eq!(hasil.intent.as_deref(), Some("majemuk"));
    // Segmen gagal menggagalkan rencana utuh, bukan sebagian.
    assert!(tafsir("buka chrome lalu xyzzy plugh frobnicate", &apps, &kosong).is_none());
}

#[test]
fn referensial_tumpukan_riwayat() {
    let apps = apps();
    let belajar = BelajarView {
        riwayat_aksi: vec![
            "buka chrome".to_string(),
            "atur volume ke 40 persen".to_string(),
        ],
        ..Default::default()
    };
    let hasil = tafsir("tutup itu", &apps, &belajar).expect("tutup itu");
    assert_eq!(hasil.langkah, vec!["tutup chrome".to_string()]);
    let hasil = tafsir("ulangi yang tadi", &apps, &belajar).expect("ulangi tadi");
    assert_eq!(hasil.langkah, vec!["atur volume ke 40 persen".to_string()]);
    let hasil = tafsir("ulangi yang sebelumnya", &apps, &belajar).expect("ulangi sebelumnya");
    assert_eq!(hasil.langkah, vec!["buka chrome".to_string()]);
    let hasil = tafsir("buka lagi dong", &apps, &belajar).expect("buka lagi");
    assert_eq!(hasil.langkah, vec!["buka chrome".to_string()]);
    // Tanpa riwayat tidak ditebak.
    assert!(tafsir("tutup itu", &apps, &BelajarView::default())
        .map(|t| t.langkah.is_empty())
        .unwrap_or(true));
    // Ulangi langkah berisiko lewat rujukan: minta persisnya.
    let berisiko = BelajarView {
        riwayat_aksi: vec!["hapus berkas laporan.pdf".to_string()],
        ..Default::default()
    };
    let hasil = tafsir("ulangi yang tadi", &apps, &berisiko).expect("jawaban jujur");
    assert!(hasil.langkah.is_empty());
    assert!(hasil.jawaban.unwrap().contains("persisnya"));
}

#[test]
fn preferensi_teramati_hanya_slot_opsional() {
    let apps = apps();
    let belajar = BelajarView {
        preferensi_teramati: vec![("volume_persen".to_string(), "40".to_string())],
        ..Default::default()
    };
    let hasil = tafsir("atur volume seperti biasa", &apps, &belajar).expect("preferensi volume");
    assert_eq!(hasil.langkah, vec!["atur volume ke 40 persen".to_string()]);
    // Persen yang disebut menang atas preferensi.
    let hasil = tafsir("atur volume ke 70 persen", &apps, &belajar).expect("persen disebut");
    assert_eq!(hasil.langkah, vec!["atur volume ke 70 persen".to_string()]);
    // Slot wajib aplikasi tidak diisi preferensi.
    assert!(tafsir("buka aplikasinya", &apps, &belajar)
        .map(|t| t.langkah.iter().all(|l| !l.starts_with("buka ")))
        .unwrap_or(true));
}

#[test]
fn pengetahuan_antitesis_terjawab() {
    let apps = apps();
    let kosong = BelajarView::default();
    let hasil = tafsir("apa beda ganti nama dan hapus berkas", &apps, &kosong)
        .expect("beda ganti nama hapus");
    assert!(hasil.jawaban.unwrap().contains("menghilangkan"));
    let hasil = tafsir("ibukota papua barat apa", &apps, &kosong).expect("ibukota papua barat");
    assert!(hasil.jawaban.unwrap().contains("Manokwari"));
    let hasil = tafsir("ibukota papua apa", &apps, &kosong).expect("ibukota papua");
    assert!(hasil.jawaban.unwrap().contains("Jayapura"));
}
