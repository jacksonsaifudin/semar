//! Regresi desimal berawalan nol: "0,125" dan "0.500" adalah
//! pecahan desimal, bukan ribuan bertitik gaya Indonesia.
//! Ribuan sungguhan ("1.000") wajib tetap terbaca seribu.

use semar::bahasa::urai_angka_kata;
use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-9),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

#[test]
fn desimal_koma_berawalan_nol_bukan_ribuan() {
    dekat("0,125 kali 8 berapa", 1.0);
    dekat("0.125 kali 8 berapa", 1.0);
}

#[test]
fn desimal_titik_berawalan_nol_bukan_ribuan() {
    dekat("0.500 tambah 0.250 berapa", 0.75);
    dekat("0,500 tambah 0,250 berapa", 0.75);
}

#[test]
fn ribuan_bertitik_tetap_ribuan() {
    dekat("1.000 tambah 1 berapa", 1001.0);
    dekat("150.000 tambah 50.000 berapa", 200_000.0);
    dekat("2.000.000 dibagi 2 berapa", 1_000_000.0);
}

#[test]
fn urai_angka_kata_membedakan_desimal_dan_ribuan() {
    let desimal = urai_angka_kata(&["0.125".to_string()]);
    assert!(
        desimal.is_some_and(|(v, pakai)| (v - 0.125).abs() < 1e-9 && pakai == 1),
        "0.125 harus desimal, dapat {desimal:?}"
    );
    let ribuan = urai_angka_kata(&["1.000".to_string()]);
    assert!(
        ribuan.is_some_and(|(v, pakai)| (v - 1000.0).abs() < 1e-9 && pakai == 1),
        "1.000 harus ribuan, dapat {ribuan:?}"
    );
}
