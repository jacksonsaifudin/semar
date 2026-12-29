use semar::otak_lokal::{tafsir, BelajarView};
use std::collections::BTreeSet;

#[test]
fn probe2() {
    let apps: BTreeSet<String> = [
        "chrome",
        "edge",
        "firefox",
        "notepad",
        "calculator",
        "explorer",
        "word",
        "excel",
        "settings",
        "paint",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let kosong = BelajarView::default();
    let tugas = [
        "bluetooth-nya hidupin dong",
        "matiin bluetooth sekarang",
        "nyalakan mode pesawat lalu matikan wifi",
        "wifi mati, hidupkan lagi ya",
        "tolong aktifkan hotspot",
        "nonaktifkan mode pesawatnya",
        "buka chrome terus putar lagu di spotify",
        "kecilkan volume sampai 20 persen lalu buka youtube",
        "berapa 15 persen dari 2 juta",
        "akar kuadrat 144 ditambah 7 kali 3",
        "setengah dari tiga perempat jam berapa menit",
        "ingatkan aku jam setengah delapan malam buat minum obat",
        "siapa presiden pertama indonesia dan kapan lahirnya",
        "ibukota jawa tengah apa",
        "besok cuaca di semarang gimana",
        "terjemahkan selamat pagi ke bahasa inggris",
        "buat folder namanya laporan di desktop lalu buka folder itu",
        "screenshot layar lalu simpan",
        "kunci layar sekarang",
        "berapa hari dari 28 desember sampai 1 januari",
    ];
    for t in tugas {
        match tafsir(t, &apps, &kosong) {
            Some(h) => println!(
                "OK   | {t} => langkah={:?} jawaban={:?}",
                h.langkah, h.jawaban
            ),
            None => println!("NONE | {t}"),
        }
    }
}
