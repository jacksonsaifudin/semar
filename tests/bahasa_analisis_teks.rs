//! Analisis teks lokal Bahasa Indonesia: jumlah huruf/kata/
//! kalimat/vokal/konsonan, eja, balik, palindrom, huruf
//! pertama/terakhir, dan kata terpanjang/terpendek dijawab
//! deterministik tanpa API, tanpa menelan perintah aplikasi,
//! perintah menulis, atau pertanyaan hitung.

use std::collections::BTreeSet;

use semar::bahasa::jawab_analisis_teks;
use semar::otak_lokal::{tafsir, BelajarView};

fn jawab(teks: &str) -> String {
    jawab_analisis_teks(teks).unwrap_or_else(|| panic!("tidak terjawab lokal: {teks}"))
}

#[test]
fn jumlah_huruf_kata_dan_frasa() {
    assert_eq!(
        jawab("berapa huruf dalam kata semar"),
        "Kata \"semar\" mempunyai 5 huruf."
    );
    assert_eq!(
        jawab("berapa jumlah huruf pada kata 'kucing'"),
        "Kata \"kucing\" mempunyai 6 huruf."
    );
    // Spasi dan tanda baca bukan huruf.
    assert_eq!(
        jawab("jumlah huruf dalam frasa 'halo, dunia!'"),
        "Frasa \"halo, dunia!\" mempunyai 9 huruf."
    );
    assert_eq!(
        jawab("kata semar ada berapa huruf?"),
        "Kata \"semar\" mempunyai 5 huruf."
    );
    assert_eq!(
        jawab("tolong hitung huruf dalam kata SEMAR dong"),
        "Kata \"SEMAR\" mempunyai 5 huruf."
    );
    // Huruf beraksen tetap huruf alfabetik Unicode.
    assert_eq!(
        jawab("berapa huruf kata café"),
        "Kata \"café\" mempunyai 4 huruf."
    );
}

#[test]
fn jumlah_kata_kalimat_dan_teks_berkutip() {
    assert_eq!(
        jawab("berapa kata dalam kalimat 'kucing itu tidur nyenyak'"),
        "Kalimat \"kucing itu tidur nyenyak\" mempunyai 4 kata."
    );
    // Tanda baca memisahkan rangkaian alfanumerik.
    assert_eq!(
        jawab("jumlah kata dalam teks \"halo, dunia! apa kabar?\""),
        "Teks \"halo, dunia! apa kabar?\" mempunyai 4 kata."
    );
    assert_eq!(
        jawab("kalimat 'satu dua tiga' ada berapa kata"),
        "Kalimat \"satu dua tiga\" mempunyai 3 kata."
    );
}

#[test]
fn jumlah_kalimat_dengan_desimal_dan_singkatan() {
    assert_eq!(
        jawab("berapa kalimat dalam teks 'Halo dunia. Apa kabar? Baik!'"),
        "Teks \"Halo dunia. Apa kabar? Baik!\" mempunyai 3 kalimat."
    );
    // Desimal dan singkatan tidak memecah kalimat.
    assert_eq!(
        jawab(
            "jumlah kalimat dalam teks 'Dr. Budi membeli 3.5 kg beras. Ia pulang, dll. lalu tidur.'"
        ),
        "Teks \"Dr. Budi membeli 3.5 kg beras. Ia pulang, dll. lalu tidur.\" mempunyai 2 kalimat."
    );
    // Tanpa pengakhir tetap satu kalimat; elipsis satu pengakhir.
    assert_eq!(
        jawab("berapa kalimat dalam teks 'satu kalimat tanpa titik'"),
        "Teks \"satu kalimat tanpa titik\" mempunyai 1 kalimat."
    );
    assert_eq!(
        jawab("berapa kalimat dalam teks 'Halo... Apa kabar?!'"),
        "Teks \"Halo... Apa kabar?!\" mempunyai 2 kalimat."
    );
}

#[test]
fn huruf_vokal_dan_konsonan() {
    assert_eq!(
        jawab("berapa huruf vokal dalam kata semar"),
        "Kata \"semar\" mempunyai 2 huruf vokal."
    );
    assert_eq!(
        jawab("berapa huruf konsonan dalam kata semar"),
        "Kata \"semar\" mempunyai 3 huruf konsonan."
    );
    // Kapital tetap dihitung; gabungan dijawab sekaligus.
    assert_eq!(
        jawab("jumlah vokal dan konsonan pada frasa 'Halo Dunia'"),
        "Frasa \"Halo Dunia\" mempunyai 5 huruf vokal dan 4 huruf konsonan."
    );
    assert_eq!(
        jawab("kata kucing ada berapa konsonan"),
        "Kata \"kucing\" mempunyai 4 huruf konsonan."
    );
}

#[test]
fn eja_kata_dan_frasa() {
    assert_eq!(jawab("eja kata semar"), "Ejaan kata \"semar\": s-e-m-a-r.");
    assert_eq!(
        jawab("bagaimana ejaan kata 'kucing'"),
        "Ejaan kata \"kucing\": k-u-c-i-n-g."
    );
    assert_eq!(
        jawab("tolong eja frasa 'halo dunia' dong"),
        "Ejaan frasa \"halo dunia\": h-a-l-o d-u-n-i-a."
    );
}

#[test]
fn balik_kata_dan_frasa_apa_adanya() {
    assert_eq!(
        jawab("balik kata semar"),
        "Kata \"semar\" dibalik menjadi \"rames\"."
    );
    assert_eq!(
        jawab("balikkan frasa 'halo dunia'"),
        "Frasa \"halo dunia\" dibalik menjadi \"ainud olah\"."
    );
    assert_eq!(
        jawab("kata kucing dibalik jadi apa"),
        "Kata \"kucing\" dibalik menjadi \"gnicuk\"."
    );
}

#[test]
fn palindrom_ya_dan_bukan() {
    let ya = jawab("apakah kata katak palindrom");
    assert!(ya.starts_with("Ya,"), "{ya}");
    assert!(ya.contains("adalah palindrom"), "{ya}");
    // Spasi dan kapital diabaikan.
    let frasa = jawab("apakah frasa 'Kasur Rusak' palindrom?");
    assert!(frasa.starts_with("Ya,"), "{frasa}");
    let bukan = jawab("apakah kata semar palindrom");
    assert!(bukan.starts_with("Bukan,"), "{bukan}");
    assert!(bukan.contains("bukan palindrom"), "{bukan}");
    assert!(bukan.contains("\"rames\""), "{bukan}");
}

#[test]
fn huruf_pertama_dan_terakhir() {
    assert_eq!(
        jawab("apa huruf pertama kata semar"),
        "Huruf pertama kata \"semar\" adalah \"s\"."
    );
    assert_eq!(
        jawab("huruf terakhir kata semar apa"),
        "Huruf terakhir kata \"semar\" adalah \"r\"."
    );
    assert_eq!(
        jawab("sebutkan huruf pertama dan terakhir kata kucing"),
        "Huruf pertama kata \"kucing\" adalah \"k\" dan huruf terakhirnya \"g\"."
    );
}

#[test]
fn kata_terpanjang_dan_terpendek_seri_yang_pertama() {
    assert_eq!(
        jawab("apa kata terpanjang dalam kalimat 'kucing itu tidur'"),
        "Kata terpanjang dalam kalimat \"kucing itu tidur\" adalah \"kucing\" (6 huruf)."
    );
    assert_eq!(
        jawab("kata terpendek dalam kalimat 'kucing itu tidur'"),
        "Kata terpendek dalam kalimat \"kucing itu tidur\" adalah \"itu\" (3 huruf)."
    );
    // Seri: yang pertama disebut, jumlah serinya dinyatakan.
    let seri = jawab("kata apa yang paling panjang dalam kalimat 'kucing anjing burung'");
    assert!(seri.contains("\"kucing\" (6 huruf)"), "{seri}");
    assert!(seri.contains("Ada 3 kata sama panjang"), "{seri}");
    let seri_pendek = jawab("dalam teks 'aku dan dia pergi' kata apa yang terpendek");
    assert!(seri_pendek.contains("\"aku\" (3 huruf)"), "{seri_pendek}");
}

#[test]
fn anti_telan_perintah_dan_pertanyaan_lain() {
    for teks in [
        // Perintah aplikasi bukan analisis teks.
        "buka kalkulator",
        "buka chrome",
        // Tanpa target jelas tidak ditebak.
        "berapa huruf",
        "berapa huruf dalam kata",
        "eja kata",
        "apakah palindrom",
        // Menulis kata adalah perintah menulis, bukan eja.
        "tulis kata semar di catatan",
        "ketik kata semar",
        // Balik arah halaman bukan membalik kata.
        "balik ke halaman sebelumnya",
        "balik lagi ke chrome",
        // Pertanyaan hitung tetap milik modul hitung.
        "berapa FPB dari 24 dan 36",
        "berapa 12 tambah 30",
        // Frasa/kalimat/teks tanpa kutip tidak ditelan.
        "berapa kata dalam kalimat kucing itu tidur",
        "berapa kalimat dalam teks halo dunia apa kabar",
        "kata terpanjang dalam kalimat kucing itu tidur",
        // Sisa kata tidak dikenal sesudah target.
        "berapa huruf dalam kata semar dan kucing",
        "eja kata semar sekarang juga di catatan",
        "balik kata semar lalu buka chrome",
        // Target kata tanpa kutip hanya satu token.
        "berapa huruf dalam kata halo dunia",
    ] {
        assert_eq!(jawab_analisis_teks(teks), None, "tertelen: {teks}");
    }
}

#[test]
fn otak_lokal_menjawab_analisis_teks_tanpa_langkah() {
    let apps = BTreeSet::from(["chrome".to_string()]);
    let hasil = tafsir(
        "berapa huruf dalam kata semar",
        &apps,
        &BelajarView::default(),
    )
    .expect("otak lokal menjawab analisis teks");
    assert!(
        hasil.langkah.is_empty(),
        "jadi langkah: {:?}",
        hasil.langkah
    );
    assert_eq!(hasil.intent.as_deref(), Some("analisis_teks"));
    assert_eq!(
        hasil.jawaban.as_deref(),
        Some("Kata \"semar\" mempunyai 5 huruf.")
    );
}

#[test]
fn palindrom_dengan_adalah_dan_terpanjang_dengan_apa_penutup() {
    let palindrom = jawab_analisis_teks("apakah kata katak adalah palindrom")
        .expect("palindrom dengan adalah terjawab");
    assert!(palindrom.contains("adalah palindrom"), "{palindrom}");
    let terpanjang =
        jawab_analisis_teks("kata terpanjang dalam kalimat 'aku belajar pemrograman' apa")
            .expect("terpanjang dengan apa penutup terjawab");
    assert!(terpanjang.contains("pemrograman"), "{terpanjang}");
    assert_eq!(jawab_analisis_teks("apakah kata katak adalah hewan"), None);
    assert_eq!(
        jawab_analisis_teks("kata terpanjang dalam kalimat 'aku belajar' kemarin"),
        None
    );
}
