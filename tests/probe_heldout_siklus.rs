use semar::otak_lokal::{tafsir, BelajarView};
use std::collections::BTreeSet;

#[test]
fn probe() {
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
        "bukain dong chromenya buat browsing",
        "tolong tutupin notepadnya ya",
        "suara laptopnya gedein dikit aja",
        "layarnya redupin sedikit dong semar",
        "wifi-nya nyalain lagi dong",
        "mode pesawatnya matiin aja",
        "jam berapa sekarang di laptop ini",
        "baterai laptopku tinggal berapa ya",
        "folder unduhannya bukain dong",
        "tangkap layar sekarang juga",
        "buka chrome lalu kecilkan suaranya sedikit",
        "siapkan buat nonton: redupkan layar dan besarkan volume",
        "buka notepad terus ketik halo bos",
        "tutup chrome dan buka firefox",
        "nyalakan wifi lalu buka chrome",
        "sebelum tidur redupkan layar dan kecilkan volume",
        "jangan tutup chrome, tutup firefox saja",
        "bukan volume yang dinaikkan, kecerahannya saja",
        "tidak usah matikan laptop, kecilkan volume saja",
        "bukan chrome maksudku firefox yang dibuka",
        "jangan dulu buka word, buka excel saja",
        "berapa delapan puluh persen dari lima ratus ribu",
        "akar kuadrat dari dua ratus dua puluh lima berapa",
        "seratus dua puluh dibagi tiga hasilnya",
        "harga dua juta diskon tiga puluh persen bayar berapa",
        "tujuh belas kali enam berapa",
        "dua setengah jam berapa menit",
        "lima kilometer berapa meter",
        "suhu tiga puluh derajat celsius berapa fahrenheit",
        "ibu kota jawa tengah apa",
        "berapa jumlah pulau besar di indonesia",
        "cara menyalakan wifi yang benar gimana",
        "siapa presiden pertama indonesia",
        "apa itu semar",
        "siapa penemu telepon genggam pertama di mars",
        "berapa harga saham besok",
        "format disknya sekarang",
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
