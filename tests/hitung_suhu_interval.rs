//! Konversi suhu titik vs selisih/interval dan frasa
//! "di bawah nol" pada penafsir hitung Bahasa Indonesia.
//!
//! Titik (bacaan suhu) memakai rumus afine penuh termasuk
//! geseran titik nol; selisih hanya faktor skala tanpa
//! +32/273,15. "X derajat di bawah nol" adalah titik -X,
//! dan kata titik akhir (sampai/menjadi/mencapai) mengalahkan
//! penanda perubahan di depannya.

use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    let toleransi = 1e-9 * harap.abs().max(1.0);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < toleransi),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab"))
        .jawaban
}

#[test]
fn interval_naik_tanpa_geseran_titik_nol() {
    dekat("suhu naik 10 derajat celsius berapa fahrenheit", 18.0);
    dekat("kenaikan suhu 5 kelvin berapa fahrenheit", 9.0);
    dekat("bertambah 15 derajat fahrenheit berapa celsius", 25.0 / 3.0);
    // "Sebesar" berpasangan kata perubahan tetap interval.
    dekat(
        "suhu naik sebesar 10 derajat celsius berapa fahrenheit",
        18.0,
    );
    dekat(
        "kenaikan suhu sebesar 10 derajat celsius berapa kelvin",
        10.0,
    );
    assert!(
        jawaban("suhu naik 10 derajat celsius berapa fahrenheit")
            .contains("naik 18 derajat Fahrenheit"),
        "{}",
        jawaban("suhu naik 10 derajat celsius berapa fahrenheit")
    );
}

#[test]
fn interval_turun_arah_disebut_besar_positif() {
    dekat("suhu turun 9 derajat fahrenheit berapa celsius", 5.0);
    dekat("turun 5 kelvin berapa fahrenheit", 9.0);
    dekat("berkurang 10 derajat celsius berapa kelvin", 10.0);
    dekat("penurunan suhu 10 derajat celsius berapa fahrenheit", 18.0);
    dekat("suhu menurun 18 derajat fahrenheit berapa kelvin", 10.0);
    let j = jawaban("suhu turun 9 derajat fahrenheit berapa celsius");
    assert!(j.contains("turun 5 derajat Celsius"), "{j}");
    assert!(!j.contains("-5"), "{j}");
    let j = jawaban("berkurang 10 derajat celsius berapa kelvin");
    assert!(j.contains("turun 10 kelvin"), "{j}");
}

#[test]
fn interval_netral_selisih_perbedaan_perubahan_beda() {
    dekat("selisih 18 derajat fahrenheit berapa celsius", 10.0);
    dekat("perbedaan suhu 20 derajat celsius berapa kelvin", 20.0);
    dekat("perubahan suhu 10 derajat celsius berapa fahrenheit", 18.0);
    dekat("beda suhu 9 derajat fahrenheit berapa celsius", 5.0);
    dekat("selisihnya 10 kelvin berapa celsius", 10.0);
    dekat("suhu meningkat 10 derajat celsius berapa kelvin", 10.0);
}

#[test]
fn sebesar_sendiri_adalah_titik() {
    dekat("suhu sebesar 10 derajat celsius berapa fahrenheit", 50.0);
    dekat("10 derajat celsius berapa fahrenheit", 50.0);
}

#[test]
fn di_bawah_nol_titik_negatif() {
    // Skala sumber tak disebut: dianggap Celsius, disebutkan.
    dekat("5 derajat di bawah nol berapa fahrenheit", 23.0);
    dekat("5 derajat di bawah nol berapa kelvin", 268.15);
    let j = jawaban("5 derajat di bawah nol berapa fahrenheit");
    assert!(j.contains("-5 derajat Celsius"), "{j}");
    assert!(j.contains("23 derajat Fahrenheit"), "{j}");
    // Skala sumber disebut eksplisit.
    dekat("10 derajat celsius di bawah nol berapa fahrenheit", 14.0);
    dekat(
        "5 derajat fahrenheit di bawah nol berapa celsius",
        -185.0 / 9.0,
    );
    dekat("lima derajat di bawah nol berapa fahrenheit", 23.0);
    dekat("5 derajat di bawah titik nol berapa fahrenheit", 23.0);
    dekat("suhu 5 di bawah nol berapa fahrenheit", 23.0);
}

#[test]
fn penanda_ganda_runtuh_satu_minus() {
    dekat("minus 5 derajat di bawah nol berapa fahrenheit", 23.0);
    dekat("minus lima derajat di bawah nol berapa fahrenheit", 23.0);
    dekat(
        "negatif 10 derajat celsius di bawah nol berapa fahrenheit",
        14.0,
    );
}

#[test]
fn titik_akhir_mengalahkan_penanda_turun() {
    dekat(
        "suhu turun sampai 5 derajat di bawah nol berapa fahrenheit",
        23.0,
    );
    dekat(
        "suhu turun menjadi 5 derajat di bawah nol berapa fahrenheit",
        23.0,
    );
    dekat(
        "suhu mencapai 5 derajat di bawah nol berapa fahrenheit",
        23.0,
    );
    // Tanpa "di bawah nol" pun sampai + angka adalah titik akhir.
    dekat(
        "suhu turun sampai 5 derajat celsius berapa fahrenheit",
        41.0,
    );
}

#[test]
fn gerbang_konteks_bukan_suhu_tetap_none() {
    assert_eq!(nilai("saldo 5 di bawah nol berapa fahrenheit"), None);
    assert_eq!(
        nilai("saldo 5 derajat di bawah nol berapa fahrenheit"),
        None
    );
    // Tanpa konteks suhu/skala sumber, "di bawah nol" tidak memicu.
    assert_eq!(nilai("5 di bawah nol berapa fahrenheit"), None);
    assert_eq!(nilai("skor 5 derajat di bawah nol berapa fahrenheit"), None);
    assert_eq!(nilai("300 kelvin berapa meter"), None);
}

#[test]
fn titik_di_bawah_nol_mutlak_tidak_fisik() {
    assert_eq!(nilai("minus 5 kelvin berapa celsius"), None);
    assert_eq!(nilai("5 kelvin di bawah nol berapa celsius"), None);
    assert_eq!(nilai("minus 300 derajat celsius berapa fahrenheit"), None);
    assert_eq!(nilai("minus 500 derajat fahrenheit berapa celsius"), None);
    // Tepat nol mutlak sah.
    dekat("0 kelvin berapa celsius", -273.15);
    dekat("minus 273,15 derajat celsius berapa kelvin", 0.0);
    // Interval kelvin negatif sah, beda dari titik negatif.
    dekat("turun 5 kelvin berapa celsius", 5.0);
}

#[test]
fn titik_lama_tidak_regresi() {
    dekat("10 derajat celsius berapa fahrenheit", 50.0);
    dekat("minus 40 derajat celsius berapa fahrenheit", -40.0);
    dekat("minus lima derajat celsius berapa kelvin", 268.15);
    dekat("negatif 10 derajat fahrenheit berapa celsius", -210.0 / 9.0);
    dekat("0 derajat celsius berapa kelvin", 273.15);
    dekat("100 celsius ke fahrenheit", 212.0);
    dekat("212 fahrenheit ke celsius", 100.0);
    assert_eq!(
        jawaban("10 derajat celsius berapa fahrenheit"),
        "10 derajat Celsius = 50 derajat Fahrenheit, Bos."
    );
    assert_eq!(
        jawaban("0 derajat celsius berapa kelvin"),
        "0 derajat Celsius = 273,15 kelvin, Bos."
    );
}

#[test]
fn heldout_siklus_1558_dua_puluh_kasus() {
    // Tabel persis kasus held-out siklus ini; None berarti
    // pertanyaan tidak boleh dijawab sebagai konversi suhu.
    let kasus: [(&str, Option<f64>); 20] = [
        ("suhu naik 10 derajat celsius berapa fahrenheit", Some(18.0)),
        ("suhu turun 9 derajat fahrenheit berapa celsius", Some(5.0)),
        ("selisih 18 derajat fahrenheit berapa celsius", Some(10.0)),
        ("kenaikan suhu 5 kelvin berapa fahrenheit", Some(9.0)),
        ("5 derajat di bawah nol berapa fahrenheit", Some(23.0)),
        ("minus lima derajat celsius berapa kelvin", Some(268.15)),
        (
            "10 derajat celsius di bawah nol berapa fahrenheit",
            Some(14.0),
        ),
        (
            "suhu turun sampai 5 derajat di bawah nol berapa fahrenheit",
            Some(23.0),
        ),
        ("10 derajat celsius berapa fahrenheit", Some(50.0)),
        ("minus 40 derajat celsius berapa fahrenheit", Some(-40.0)),
        ("saldo 5 di bawah nol berapa fahrenheit", None),
        ("minus 5 kelvin berapa celsius", None),
        ("turun 5 kelvin berapa fahrenheit", Some(9.0)),
        (
            "perbedaan suhu 20 derajat celsius berapa kelvin",
            Some(20.0),
        ),
        (
            "suhu sebesar 10 derajat celsius berapa fahrenheit",
            Some(50.0),
        ),
        (
            "bertambah 15 derajat fahrenheit berapa celsius",
            Some(25.0 / 3.0),
        ),
        (
            "negatif 10 derajat fahrenheit berapa celsius",
            Some(-210.0 / 9.0),
        ),
        ("0 derajat celsius berapa kelvin", Some(273.15)),
        ("berkurang 10 derajat celsius berapa kelvin", Some(10.0)),
        ("minus 5 derajat di bawah nol berapa fahrenheit", Some(23.0)),
    ];
    let mut lolos = 0usize;
    for (teks, harap) in kasus {
        let dapat = nilai(teks);
        let cocok = match (dapat, harap) {
            (None, None) => true,
            (Some(v), Some(h)) => (v - h).abs() < 1e-9 * h.abs().max(1.0),
            _ => false,
        };
        assert!(cocok, "{teks:?} harus {harap:?}, dapat {dapat:?}");
        lolos += 1;
    }
    assert_eq!(lolos, 20);
}

#[test]
fn uji_musuh_tanda_dan_arah_suhu() {
    // Naik minus = turun; turun minus = naik. Jawaban tidak
    // boleh menyebut arah yang bertentangan dengan besarnya.
    dekat("suhu naik minus 5 derajat celsius berapa fahrenheit", 9.0);
    let j = jawaban("suhu naik minus 5 derajat celsius berapa fahrenheit");
    assert!(j.contains("turun 9 derajat Fahrenheit"), "{j}");
    dekat("suhu turun minus 5 derajat celsius berapa fahrenheit", 9.0);
    let j = jawaban("suhu turun minus 5 derajat celsius berapa fahrenheit");
    assert!(j.contains("naik 9 derajat Fahrenheit"), "{j}");
    // Tujuan disebut di depan: skala sesudah angka adalah sumber.
    dekat("berapa fahrenheit 10 derajat celsius", 50.0);
    dekat("berapa celsius 212 derajat fahrenheit", 100.0);
    // Dua titik dari-ke tidak boleh dijawab sebagai titik pertama.
    assert_eq!(
        nilai("suhu naik dari 10 derajat celsius ke 20 derajat celsius berapa fahrenheit"),
        None
    );
    assert_eq!(
        nilai("dari 10 derajat celsius menjadi 20 derajat celsius berapa fahrenheit"),
        None
    );
}

#[test]
fn arah_ke_tujuan_dari_sumber_tidak_terbalik() {
    // Skala sesudah "ke" adalah tujuan, bukan sumber.
    dekat("ubah 10 ke fahrenheit dari celsius", 50.0);
    dekat("10 derajat ke fahrenheit dari celsius", 50.0);
    dekat("ubah 50 ke celsius dari fahrenheit", 10.0);
    dekat("10 ke kelvin dari celsius", 283.15);
    dekat("ubah 10 menjadi fahrenheit dari celsius", 50.0);
    dekat("ubah 10 ke derajat fahrenheit dari celsius", 50.0);
    dekat("ubah 10 dalam fahrenheit dari derajat celsius", 50.0);
    // Bentuk biasa tetap benar.
    dekat("10 derajat celsius ke fahrenheit", 50.0);
    dekat("berapa fahrenheit 10 derajat celsius", 50.0);
}
