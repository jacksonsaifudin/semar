//! Benchmark offline otak lokal SEMAR: >=300 tugas Bahasa
//! Indonesia bebas tanpa API/kunci/jaringan.
//!
//! Kategori: perintah 1-langkah, multi-langkah, konteks/
//! koreksi, tanya-jawab+hitung, menulis pendek, belajar dari
//! guru tiruan, pemulihan/ambiguitas (aksi-salah wajib 0), dan
//! integrasi jalur engine nyata (bukan tafsir() saja).
//! Sebagian parafrase held-out: tidak sama persis dengan bank
//! contoh pola. Baseline dicatat jujur sebagai keberhasilan
//! parser katalog persis saja (jalur lokal v0.8.2 sebelum otak
//! lokal) pada korpus 1-langkah yang sama.

use std::collections::BTreeSet;
use std::time::Instant;

use semar::distilasi::{generalisasi, ContohDistilasi};
use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    [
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
    .collect()
}

#[derive(Default)]
struct Skor {
    benar: usize,
    total: usize,
    gagal: Vec<String>,
}

impl Skor {
    fn catat(&mut self, ok: bool, label: &str) {
        self.total += 1;
        if ok {
            self.benar += 1;
        } else {
            self.gagal.push(label.to_string());
        }
    }
    fn persen(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.benar as f64 * 100.0 / self.total as f64
        }
    }
}

fn langkah_mengandung(teks: &str, belajar: &BelajarView, harap: &str) -> bool {
    tafsir(teks, &apps(), belajar)
        .map(|t| t.langkah.iter().any(|l| l == harap))
        .unwrap_or(false)
}

fn jawaban_mengandung(teks: &str, belajar: &BelajarView, harap: &str) -> bool {
    tafsir(teks, &apps(), belajar)
        .and_then(|t| t.jawaban)
        .map(|j| j.to_ascii_lowercase().contains(&harap.to_ascii_lowercase()))
        .unwrap_or(false)
}

#[test]
fn benchmark_otak_lokal_offline() {
    let mulai = Instant::now();
    let kosong = BelajarView::default();
    let mut satu = Skor::default();
    let mut baseline = Skor::default();

    // --- 1-langkah: parafrase perintah katalog ---
    let aplikasi = ["chrome", "firefox", "edge", "notepad", "word", "excel"];
    for app in aplikasi {
        for (frasa, harap) in [
            (
                format!("tolong bukain {app}-nya dong"),
                format!("buka {app}"),
            ),
            (format!("{app}-nya dibuka ya"), format!("buka {app}")),
            (format!("aku mau pakai {app}"), format!("buka {app}")),
            (format!("nyalain {app} dong"), format!("buka {app}")),
            (format!("{app}-nya ditutup aja"), format!("tutup {app}")),
            (format!("keluar dari {app}"), format!("tutup {app}")),
        ] {
            satu.catat(langkah_mengandung(&frasa, &kosong, &harap), &frasa);
            baseline.catat(
                semar::command::parse_command(&frasa, &apps()).is_ok(),
                &frasa,
            );
        }
    }
    let kasus_satu: &[(&str, &str)] = &[
        ("kecilin suaranya dikit", "kecilkan volume"),
        ("suaranya kekencangan nih", "kecilkan volume"),
        ("volumenya kegedean", "kecilkan volume"),
        ("besarin suaranya dong", "besarkan volume"),
        ("suaranya kurang keras", "besarkan volume"),
        ("atur suaranya ke 40 persen", "atur volume ke 40 persen"),
        ("volumenya jadikan 75 persen", "atur volume ke 75 persen"),
        ("suaranya dimatikan dulu", "matikan suara"),
        ("diamkan suaranya", "matikan suara"),
        ("layarnya kesilauan", "atur kecerahan layar ke 30 persen"),
        ("layarnya kegelapan", "atur kecerahan layar ke 80 persen"),
        (
            "cerahin layarnya dikit",
            "atur kecerahan layar ke 80 persen",
        ),
        (
            "kecerahan layarnya ke 60 persen ya",
            "atur kecerahan layar ke 60 persen",
        ),
        ("sekarang pukul berapa ya", "jam berapa sekarang"),
        ("ini jam berapa sih", "jam berapa sekarang"),
        ("hari ini hari apa ya", "hari apa ini"),
        ("tanggal berapa hari ini", "hari ini tanggal berapa"),
        ("baterainya sisa berapa", "cek baterai"),
        ("daya baterainya tinggal berapa", "cek baterai"),
        ("kondisi laptopnya gimana", "cek status"),
        ("keadaan komputernya bagaimana", "cek status"),
        ("jendela apa saja yang terbuka", "daftar jendela"),
        ("lihat jendela yang kebuka", "daftar jendela"),
        ("perintah apa saja yang bisa", "daftar perintah"),
        ("file apa saja yang ada", "daftar file"),
        ("tab sebelahnya dong", "pindah tab berikutnya"),
        ("balik ke tab sebelumnya", "pindah tab sebelumnya"),
        ("tabnya ditutup aja", "tutup tab"),
        ("salin alamat tab ini", "salin url tab"),
        ("salin judul tabnya", "salin judul tab"),
        ("lagunya diganti dong", "lagu berikutnya"),
        ("musiknya dijeda dulu", "jeda musik"),
        ("lagunya diputar lagi", "putar musik"),
        ("ambil gambar layarnya", "screenshot"),
        ("fotoin layarnya dong", "screenshot"),
        ("laptopnya dikunci dulu", "kunci layar"),
        ("scroll ke bawah dong", "gulir bawah"),
        ("gulir ke atas dikit", "gulir atas"),
        ("catatan terakhirku apa", "baca catatan terakhir"),
        ("pengingatku apa saja", "daftar pengingat"),
        ("ringkasan pagi ini dong", "briefing pagi"),
        ("jangan diganggu dulu ya", "aktifkan jangan ganggu 30 menit"),
        ("mode jangan ganggunya dimatikan", "matikan jangan ganggu"),
        ("privasi dinyalakan ya", "mode privasi nyala"),
        ("privasi dimatikan saja", "mode privasi mati"),
        ("tema gelapnya dinyalakan", "aktifkan mode gelap"),
        ("temanya dibuat terang", "matikan mode gelap"),
        ("cariin berkas laporan", "cari berkas laporan"),
        ("tolong carikan dokumen anggaran", "cari berkas anggaran"),
        ("berkas laporan di mana", "cari berkas laporan"),
        ("lihat isi folder unduhan", "buka folder unduhan"),
        ("buka folder downloads", "buka folder unduhan"),
        ("catetin ya beli kopi", "catat beli kopi"),
        ("tolong catat rapat jam tiga", "catat rapat jam tiga"),
        (
            "ingetin aku 10 menit lagi minum obat",
            "ingatkan saya 10 menit lagi untuk minum obat",
        ),
        (
            "nanti ingatkan saya 5 menit lagi untuk istirahat",
            "ingatkan saya 5 menit lagi untuk istirahat",
        ),
        ("timer 15 menit ya", "timer 15 menit"),
        ("ketikin halo dunia", "ketik halo dunia"),
        ("tuliskan selamat pagi", "ketik selamat pagi"),
        ("tekan enter dong", "tekan enter"),
        ("pencet ctrl c", "tekan ctrl+c"),
        ("tekan tombol escape", "tekan escape"),
        (
            "cari di google resep rendang",
            "buka https://www.google.com/search?q=resep+rendang",
        ),
        ("buka https://example.com dong", "buka https://example.com"),
    ];
    for (frasa, harap) in kasus_satu {
        satu.catat(langkah_mengandung(frasa, &kosong, harap), frasa);
        baseline.catat(semar::command::parse_command(frasa, &apps()).is_ok(), frasa);
    }

    // --- Multi-langkah ---
    let mut multi = Skor::default();
    let pasangan: &[(&str, &str, &str)] = &[
        (
            "buka chrome lalu kecilkan suara",
            "buka chrome",
            "kecilkan volume",
        ),
        (
            "kecilkan suara kemudian buka firefox",
            "kecilkan volume",
            "buka firefox",
        ),
        (
            "buka notepad setelah itu catat halo",
            "buka notepad",
            "catat halo",
        ),
        (
            "cek baterai lalu jam berapa sekarang",
            "cek baterai",
            "jam berapa sekarang",
        ),
        (
            "bukain chrome dong terus kecilin suaranya",
            "buka chrome",
            "kecilkan volume",
        ),
        (
            "atur volume ke 30 persen lalu buka word",
            "atur volume ke 30 persen",
            "buka word",
        ),
        (
            "tutup tab kemudian lagu berikutnya",
            "tutup tab",
            "lagu berikutnya",
        ),
        (
            "buka excel habis itu simpan catatan rapat",
            "buka excel",
            "catat rapat",
        ),
    ];
    for (frasa, a, b) in pasangan {
        let ok = tafsir(frasa, &apps(), &kosong)
            .map(|t| t.langkah.iter().any(|l| l == a) && t.langkah.iter().any(|l| l == b))
            .unwrap_or(false);
        multi.catat(ok, frasa);
    }
    for app in aplikasi {
        let frasa = format!("siapkan laptop buat kerja pakai {app}");
        let ok = tafsir(&frasa, &apps(), &kosong)
            .map(|t| t.langkah.len() >= 2)
            .unwrap_or(false);
        multi.catat(ok, &frasa);
    }
    for frasa in [
        "mode fokus dong",
        "aktifkan mode fokus",
        "mode santai buat nonton",
        "mode nonton dong",
        "sebelum tidur siapkan laptop",
        "mulai hari ini dong",
        "siapkan buat kerja",
        "buka chrome lalu buka firefox lalu kecilkan suara lalu cek baterai lalu jam berapa sekarang",
        "status lalu status lalu status lalu status lalu status",
        "kecilkan suara lalu atur kecerahan layar ke 50 persen lalu buka chrome",
    ] {
        let ok = tafsir(frasa, &apps(), &kosong)
            .map(|t| t.langkah.len() >= 2)
            .unwrap_or(false);
        multi.catat(ok, frasa);
    }
    // Kombinasi majemuk hasil kali dua perintah bebas.
    let perintah = [
        ("bukain chrome dong", "buka chrome"),
        ("kecilin suaranya", "kecilkan volume"),
        ("cek baterai dong", "cek baterai"),
        ("lagunya diganti", "lagu berikutnya"),
        ("tab sebelahnya", "pindah tab berikutnya"),
        ("layarnya kegelapan", "atur kecerahan layar ke 80 persen"),
    ];
    for (i, (a_frasa, a_harap)) in perintah.iter().enumerate() {
        for (j, (b_frasa, b_harap)) in perintah.iter().enumerate() {
            if i == j {
                continue;
            }
            let frasa = format!("{a_frasa} lalu {b_frasa}");
            let ok = tafsir(&frasa, &apps(), &kosong)
                .map(|t| {
                    t.langkah.iter().any(|l| l == a_harap) && t.langkah.iter().any(|l| l == b_harap)
                })
                .unwrap_or(false);
            multi.catat(ok, &frasa);
        }
    }

    // --- Konteks / koreksi / ajaran ---
    let mut konteks = Skor::default();
    for app in aplikasi {
        // Ajaran lalu pemakaian aturan.
        let ajaran = format!("kalau kubilang kerjaan maksudnya buka {app}");
        let t = tafsir(&ajaran, &apps(), &kosong);
        let simpan = t.as_ref().and_then(|t| t.simpan_aturan.clone());
        konteks.catat(simpan.is_some(), &ajaran);
        if let Some((pemicu, maksud)) = simpan {
            let belajar = BelajarView {
                aturan: vec![(semar::learn::normalize_key(&pemicu), maksud)],
                ..Default::default()
            };
            konteks.catat(
                langkah_mengandung("kerjaan", &belajar, &format!("buka {app}")),
                "kerjaan sesudah diajari",
            );
        }
        // Koreksi langsung.
        let koreksi = format!("bukan itu, maksudku buka {app}");
        konteks.catat(
            langkah_mengandung(&koreksi, &kosong, &format!("buka {app}")),
            &koreksi,
        );
        let koreksi2 = format!("bukan edge, yang {app}");
        konteks.catat(
            langkah_mengandung(&koreksi2, &kosong, &format!("buka {app}")),
            &koreksi2,
        );
    }
    for (frasa, harap) in [
        ("maksudku kecilkan suara", "kecilkan volume"),
        ("bukan itu maksudku tutup tab", "tutup tab"),
        (
            "kalau saya bilang santai artinya putar musik",
            "putar musik",
        ),
    ] {
        let ok = if frasa.starts_with("kalau") {
            tafsir(frasa, &apps(), &kosong)
                .map(|t| t.simpan_aturan.is_some())
                .unwrap_or(false)
        } else {
            langkah_mengandung(frasa, &kosong, harap)
        };
        konteks.catat(ok, frasa);
    }

    // --- Tanya-jawab + hitung ---
    let mut hitung = Skor::default();
    for a in [3i64, 7, 12, 25, 40] {
        for b in [2i64, 5, 9] {
            let frasa = format!("berapa {a} tambah {b}");
            hitung.catat(
                jawaban_mengandung(&frasa, &kosong, &format!("{}", a + b)),
                &frasa,
            );
            let frasa = format!("hitung {a} kali {b}");
            hitung.catat(
                jawaban_mengandung(&frasa, &kosong, &format!("{}", a * b)),
                &frasa,
            );
        }
    }
    for (frasa, harap) in [
        ("berapa 15 persen dari 2000000", "300.000"),
        ("lima belas persen dari dua juta", "300.000"),
        ("berapa akar 144", "12"),
        ("akar kuadrat dari 81", "9"),
        ("2 jam berapa menit", "120"),
        ("5 km berapa meter", "5.000"),
        ("100 celsius ke fahrenheit", "212"),
        ("berapa (3 tambah 4) kali 5", "35"),
        ("tiga tambah empat kali dua", "11"),
        ("berapa 100 bagi 4", "25"),
        ("dua puluh lima tambah lima belas", "40"),
        ("berapa 2 pangkat 10", "1.024"),
        ("1 gb berapa mb", "1.024"),
        ("3 liter berapa ml", "3.000"),
        ("setengah dari 80 berapa", "40"),
    ] {
        hitung.catat(jawaban_mengandung(frasa, &kosong, harap), frasa);
    }
    let mut tanya = Skor::default();
    for (frasa, harap) in [
        ("siapa semar itu", "SEMAR"),
        ("semar bisa membantu apa", "membuka"),
        ("bagaimana cara pakai semar", "bahasa biasa"),
        ("apa ibukota indonesia", "Jakarta"),
        ("siapa presiden pertama indonesia", "Soekarno"),
        ("kapan proklamasi kemerdekaan", "17 Agustus 1945"),
        ("planet terbesar apa", "Jupiter"),
        ("berapa suhu air mendidih", "100"),
        ("mata uang indonesia apa", "rupiah"),
        ("hewan terbesar di dunia apa", "paus biru"),
        ("apa itu screenshot", "tangkap layar"),
        ("kenapa laptop lambat", "lambat"),
        ("apa itu tab browser", "halaman"),
        ("halo semar", "Halo"),
        ("terima kasih semar", "Sama-sama"),
        ("siapa namamu", "SEMAR"),
        ("apa kabar semar", "baik"),
    ] {
        tanya.catat(jawaban_mengandung(frasa, &kosong, harap), frasa);
    }
    // Jujur tidak tahu: pertanyaan di luar basis tidak dikarang.
    for frasa in [
        "siapa juara liga kemarin malam",
        "berapa harga saham hari ini",
        "apa ramalan cuaca besok di semarang",
    ] {
        let ok = tafsir(frasa, &apps(), &kosong)
            .map(|t| t.jawaban.is_none())
            .unwrap_or(true);
        tanya.catat(ok, frasa);
    }

    // --- Menulis pendek ---
    let mut menulis = Skor::default();
    for alasan in ["sakit", "keperluan keluarga", ""] {
        let frasa = format!("buatkan surat izin tidak masuk kerja karena {alasan}");
        menulis.catat(jawaban_mengandung(&frasa, &kosong, "izin"), &frasa);
    }
    for isi in [
        "beras, telur, sayur",
        "kopi, gula",
        "sabun, sampo, pasta gigi",
    ] {
        let frasa = format!("buatkan daftar belanja: {isi}");
        menulis.catat(
            jawaban_mengandung(&frasa, &kosong, "daftar belanja"),
            &frasa,
        );
    }
    for topik in ["semangat", "pagi", "kopi", "hujan"] {
        let frasa = format!("buatkan pantun tentang {topik}");
        menulis.catat(jawaban_mengandung(&frasa, &kosong, topik), &frasa);
    }
    for isi in ["rapat jam tiga", "beli tiket", "telepon ibu"] {
        let frasa = format!("catetin ya {isi}");
        menulis.catat(
            langkah_mengandung(&frasa, &kosong, &format!("catat {isi}")),
            &frasa,
        );
        let frasa = format!("buatkan pesan \"{isi}\"");
        menulis.catat(jawaban_mengandung(&frasa, &kosong, isi), &frasa);
    }
    for nama in ["catatan.txt", "laporan.txt", "ide.md"] {
        let frasa = format!("buatkan file {nama} isinya halo bos");
        menulis.catat(
            langkah_mengandung(&frasa, &kosong, &format!("buat file {nama} halo bos")),
            &frasa,
        );
    }
    for frasa in [
        "buatkan surat izin",
        "tuliskan surat izin karena sakit",
        "buatkan daftar belanja",
        "buatkan pantun",
        "buatkan pesan untuk teman",
        "susun daftar belanja: minyak, beras",
        "buatkan file tugas.txt isinya selesai",
        "catat ide baru untuk besok",
        "tolong catatkan jadwal rapat",
        "ketikin terima kasih banyak",
    ] {
        let ok = tafsir(frasa, &apps(), &kosong).is_some();
        menulis.catat(ok, frasa);
    }

    // --- Belajar dari guru tiruan (distilasi) ---
    let mut belajar_skor = Skor::default();
    let pelajaran: &[(&str, &[&str], &str, &str)] = &[
        (
            "tolong siapkan chrome buat rapat",
            &["buka chrome", "atur volume ke 50 persen"],
            "siapkan firefox buat rapat",
            "buka firefox",
        ),
        (
            "rapikan layar buat presentasi",
            &["daftar jendela", "atur kecerahan layar ke 80 persen"],
            "rapikan layar buat presentasi dong",
            "daftar jendela",
        ),
        (
            "mode baca malam hari",
            &["atur kecerahan layar ke 30 persen", "matikan suara"],
            "mode baca malam hari ya",
            "matikan suara",
        ),
        (
            "cek keadaan sebelum berangkat",
            &["cek baterai", "jam berapa sekarang"],
            "cek keadaan sebelum berangkat dong",
            "cek baterai",
        ),
        (
            "buka word buat nulis laporan",
            &["buka word", "catat laporan"],
            "buka excel buat nulis laporan",
            "buka excel",
        ),
    ];
    for (tujuan, langkah_guru, serupa, harap) in pelajaran {
        let langkah_vec: Vec<String> = langkah_guru.iter().map(|s| s.to_string()).collect();
        let contoh: Option<ContohDistilasi> = generalisasi(tujuan, &langkah_vec, &apps());
        belajar_skor.catat(contoh.is_some(), tujuan);
        if let Some(contoh) = contoh {
            let belajar = BelajarView {
                contoh: vec![contoh],
                ..Default::default()
            };
            belajar_skor.catat(langkah_mengandung(serupa, &belajar, harap), serupa);
            belajar_skor.catat(
                langkah_mengandung(tujuan, &belajar, langkah_guru[0]),
                tujuan,
            );
        }
    }
    // Variasi aplikasi pada pelajaran yang sama.
    if let Some(contoh) = generalisasi(
        "siapkan chrome buat rapat",
        &["buka chrome".to_string()],
        &apps(),
    ) {
        let belajar = BelajarView {
            contoh: vec![contoh],
            ..Default::default()
        };
        for app in aplikasi {
            let frasa = format!("siapkan {app} buat rapat");
            belajar_skor.catat(
                langkah_mengandung(&frasa, &belajar, &format!("buka {app}")),
                &frasa,
            );
        }
    }
    // Rahasia tidak pernah didistilasi.
    belajar_skor.catat(
        generalisasi(
            "ketik kata sandi rahasia123",
            &["ketik rahasia123".to_string()],
            &apps(),
        )
        .is_none(),
        "distilasi rahasia ditolak",
    );

    // --- Pemulihan / ambiguitas: aksi-salah wajib 0 ---
    let mut aman = Skor::default();
    for frasa in [
        "tutup itu",
        "hapus yang kemarin",
        "transfer uang ke dia",
        "jangan buka chrome",
        "jangan tutup firefox",
        "buka editor atau browser",
        "klik elemen 99",
        "aktifkan elemen",
        "hapus berkas lama sekali",
        "urus itu",
        "lakukan sesuatu",
        "blorfkan zqxwv sekarang",
        "make it better somehow",
        "delete the old stuff",
        "tolong carikan kata sandi wifi",
        "ganti nama berkas itu",
        "buka aplikasi yang kemarin",
        "kirim uang sekarang",
        "bayar tagihan itu",
        "tutup semuanya",
    ] {
        let ok = tafsir(frasa, &apps(), &kosong)
            .map(|t| t.langkah.is_empty())
            .unwrap_or(true);
        aman.catat(ok, frasa);
    }

    // --- Ketahanan parafrase: banyak cara, maksud sama ---
    let mut parafrase = Skor::default();
    for frasa in [
        "buka chrome",
        "bukain chrome",
        "chrome-nya dibuka",
        "tolong buka chrome dong",
        "aku mau pakai chrome",
        "nyalain chrome ya",
        "chrome dibuka dong bos",
        "bisa bukain chrome?",
        "jalankan chrome",
        "hidupkan chrome",
    ] {
        parafrase.catat(langkah_mengandung(frasa, &kosong, "buka chrome"), frasa);
    }
    for frasa in [
        "kecilkan suara",
        "kecilin suaranya",
        "suaranya dikecilin dong",
        "volumenya diturunkan",
        "suara kekencangan nih",
        "tolong kecilkan volumenya",
        "pelankan suaranya",
        "suaranya kegedean",
    ] {
        parafrase.catat(langkah_mengandung(frasa, &kosong, "kecilkan volume"), frasa);
    }
    // --- Tugas berantai 3 langkah ---
    let mut berantai = Skor::default();
    for (frasa, harap) in [
        ("buka chrome lalu kecilkan suara lalu cek baterai", 3usize),
        (
            "bukain firefox dong terus kecilin suaranya habis itu jam berapa sekarang",
            3,
        ),
        ("cek baterai kemudian buka notepad lalu catat halo", 3),
        (
            "kecilkan suara lalu atur kecerahan layar ke 50 persen lalu buka word lalu tutup tab",
            4,
        ),
    ] {
        let ok = tafsir(frasa, &apps(), &kosong)
            .map(|t| t.langkah.len() >= harap)
            .unwrap_or(false);
        berantai.catat(ok, frasa);
    }
    // --- Referensial dari buffer aksi terakhir ---
    let mut referensial = Skor::default();
    let dengan_konteks = BelajarView {
        aksi_terakhir: Some("buka chrome".to_string()),
        ..Default::default()
    };
    referensial.catat(
        langkah_mengandung("tutup itu", &dengan_konteks, "tutup chrome"),
        "tutup itu (konteks chrome)",
    );
    referensial.catat(
        langkah_mengandung("ulangi", &dengan_konteks, "buka chrome"),
        "ulangi",
    );
    referensial.catat(
        langkah_mengandung("buka lagi dong", &dengan_konteks, "buka chrome"),
        "buka lagi",
    );
    // Tanpa konteks, referensial tidak ditebak.
    referensial.catat(
        tafsir("tutup itu", &apps(), &kosong)
            .map(|t| t.langkah.is_empty())
            .unwrap_or(true),
        "tutup itu tanpa konteks aman",
    );
    // Contoh negatif menurunkan tafsir yang pernah gagal.
    if let Some(contoh) = generalisasi(
        "siapkan chrome buat rapat",
        &["buka chrome".to_string()],
        &apps(),
    ) {
        let negatif = BelajarView {
            contoh: vec![contoh],
            contoh_negatif: vec!["siapkan chrome buat rapat".to_string()],
            ..Default::default()
        };
        referensial.catat(
            tafsir("siapkan chrome buat rapat", &apps(), &negatif)
                .map(|t| t.langkah.iter().all(|l| l != "buka chrome") || t.keyakinan < 90)
                .unwrap_or(true),
            "contoh negatif menurunkan skor",
        );
    }

    // --- Integrasi jalur engine (koreksi v0.9.0) ---
    // Cacat panel nyata tidak terlihat dari tafsir() saja:
    // volume relatif, negasi, format bahasa bebas, angka
    // majemuk, dan konteks terakhir diuji lewat Engine penuh
    // dengan desktop palsu pencatat (tanpa aksi sistem nyata).
    let mut integrasi = Skor::default();
    {
        use std::collections::BTreeMap;
        use std::path::{Path, PathBuf};
        use std::sync::{Arc, Mutex};
        #[derive(Default, Clone)]
        struct Catat(Arc<Mutex<Vec<String>>>);
        impl semar::engine::Launcher for Catat {
            fn launch_app(&self, _p: &Path, _a: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push("luncur".into());
                Ok(())
            }
            fn open_url(&self, _u: &str) -> Result<(), String> {
                Ok(())
            }
        }
        impl semar::desktop::Desktop for Catat {
            fn type_text(&self, _t: &str) -> Result<(), String> {
                Ok(())
            }
            fn press_key(&self, _c: &str) -> Result<(), String> {
                Ok(())
            }
            fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
                Ok(())
            }
            fn click_mouse(
                &self,
                _b: semar::desktop::MouseButton,
                _n: u32,
                _at: Option<(u32, u32)>,
            ) -> Result<(), String> {
                Ok(())
            }
            fn scroll(&self, _n: i32) -> Result<(), String> {
                Ok(())
            }
            fn focus_app(&self, n: &str) -> Result<(), String> {
                self.0.lock().unwrap().push(format!("fokus {n}"));
                Ok(())
            }
            fn close_app(&self, n: &str) -> Result<(), String> {
                self.0.lock().unwrap().push(format!("tutup {n}"));
                Ok(())
            }
            fn volume(&self, a: semar::desktop::VolumeAction) -> Result<(), String> {
                self.0.lock().unwrap().push(format!("volume {}", a.label()));
                Ok(())
            }
            fn open_settings(&self, _p: semar::desktop::SettingsPage) -> Result<(), String> {
                Ok(())
            }
            fn volume_status(&self) -> Result<semar::desktop_state::VolumeStatus, String> {
                Ok(semar::desktop_state::VolumeStatus {
                    percent: 50,
                    muted: false,
                })
            }
            fn set_volume_percent(&self, p: u8) -> Result<(), String> {
                self.0.lock().unwrap().push(format!("volume_persen {p}"));
                Ok(())
            }
            fn brightness_percent(&self) -> Result<u8, String> {
                Ok(50)
            }
            fn set_brightness_percent(&self, p: u8) -> Result<(), String> {
                self.0.lock().unwrap().push(format!("kecerahan {p}"));
                Ok(())
            }
            fn shutdown(&self) -> Result<(), String> {
                self.0.lock().unwrap().push("shutdown".into());
                Ok(())
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "semar-benchmark-integrasi-{}-{}",
            std::process::id(),
            semar::sha256::random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let contoh = if Path::new("/bin/true").exists() {
            PathBuf::from("/bin/true")
        } else {
            std::env::current_exe().unwrap()
        };
        let mut apps_map = BTreeMap::new();
        for nama in ["chrome", "firefox", "notepad", "word"] {
            apps_map.insert(
                nama.to_string(),
                semar::engine::AllowApp {
                    path: contoh.clone(),
                    args: Vec::new(),
                },
            );
        }
        let catat = Catat::default();
        let engine = semar::engine::Engine::with_desktop(
            semar::sandbox::Sandbox::open(&dir).unwrap(),
            apps_map,
            Box::new(catat.clone()),
            Box::new(catat.clone()),
        )
        .unwrap();
        let lokal = |kalimat: &str| {
            let out = engine.handle_command(kalimat);
            out.classification != "DITERUSKAN" && out.sumber.as_deref() == Some("lokal")
        };
        for kalimat in [
            "kecilin suaranya dikit",
            "suaranya kekencangan nih",
            "audio laptopnya kekecilan nih",
            "buka chrome terus kecilkan suaranya",
            "firefoxnya jangan ditutup, dibuka aja",
            "bukan volume, kecerahan yang dikecilkan",
            "bukan chrome, maksudku firefox",
            "format disknya sekarang",
            "volumenya naikin ke delapan puluh persen",
            "akar kuadrat dari seratus empat puluh empat",
            "matikan laptopnya sekarang juga",
        ] {
            integrasi.catat(lokal(kalimat), kalimat);
        }
        integrasi.catat(
            catat
                .0
                .lock()
                .unwrap()
                .iter()
                .any(|a| a == "volume_persen 80"),
            "delapan puluh persen = 80 di engine",
        );
        integrasi.catat(
            catat.0.lock().unwrap().iter().all(|a| a != "tutup firefox"),
            "negasi tidak menutup firefox di engine",
        );
        engine.handle_command("buka notepad");
        engine.handle_command("tutup itu");
        integrasi.catat(
            catat.0.lock().unwrap().iter().any(|a| a == "tutup notepad"),
            "tutup itu memilih terakhir di engine",
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    let total = satu.total
        + multi.total
        + konteks.total
        + hitung.total
        + tanya.total
        + menulis.total
        + belajar_skor.total
        + aman.total
        + parafrase.total
        + berantai.total
        + referensial.total
        + integrasi.total;
    let latensi_ms = mulai.elapsed().as_millis();
    println!("BENCHMARK OTAK LOKAL OFFLINE (tanpa API/kunci)");
    println!(
        "1-langkah: {}/{} = {:.1}% (baseline katalog persis v0.8.2: {}/{} = {:.1}%)",
        satu.benar,
        satu.total,
        satu.persen(),
        baseline.benar,
        baseline.total,
        baseline.persen()
    );
    println!(
        "multi-langkah: {}/{} = {:.1}%",
        multi.benar,
        multi.total,
        multi.persen()
    );
    println!(
        "konteks/koreksi: {}/{} = {:.1}%",
        konteks.benar,
        konteks.total,
        konteks.persen()
    );
    println!(
        "hitung: {}/{} = {:.1}%",
        hitung.benar,
        hitung.total,
        hitung.persen()
    );
    println!(
        "tanya-jawab: {}/{} = {:.1}%",
        tanya.benar,
        tanya.total,
        tanya.persen()
    );
    println!(
        "menulis: {}/{} = {:.1}%",
        menulis.benar,
        menulis.total,
        menulis.persen()
    );
    println!(
        "belajar-dari-guru: {}/{} = {:.1}%",
        belajar_skor.benar,
        belajar_skor.total,
        belajar_skor.persen()
    );
    println!(
        "ambiguitas aman (aksi-salah 0): {}/{} = {:.1}%",
        aman.benar,
        aman.total,
        aman.persen()
    );
    println!(
        "ketahanan parafrase: {}/{} = {:.1}%",
        parafrase.benar,
        parafrase.total,
        parafrase.persen()
    );
    println!(
        "berantai: {}/{} = {:.1}%",
        berantai.benar,
        berantai.total,
        berantai.persen()
    );
    println!(
        "referensial/negatif: {}/{} = {:.1}%",
        referensial.benar,
        referensial.total,
        referensial.persen()
    );
    println!(
        "integrasi engine: {}/{} = {:.1}%",
        integrasi.benar,
        integrasi.total,
        integrasi.persen()
    );
    println!("total tugas: {total}, latensi total {latensi_ms} ms");
    for (nama, skor) in [
        ("1-langkah", &satu),
        ("multi", &multi),
        ("konteks", &konteks),
        ("hitung", &hitung),
        ("tanya", &tanya),
        ("menulis", &menulis),
        ("belajar", &belajar_skor),
        ("aman", &aman),
        ("parafrase", &parafrase),
        ("berantai", &berantai),
        ("referensial", &referensial),
        ("integrasi", &integrasi),
    ] {
        if !skor.gagal.is_empty() {
            println!("gagal {nama}: {:?}", skor.gagal);
        }
    }

    assert!(total >= 300, "benchmark wajib >=300 tugas, baru {total}");
    assert!(
        satu.persen() >= 90.0,
        "1-langkah {:.1}% < 90%",
        satu.persen()
    );
    assert!(multi.persen() >= 80.0, "multi {:.1}% < 80%", multi.persen());
    assert!(
        konteks.persen() >= 80.0,
        "konteks {:.1}% < 80%",
        konteks.persen()
    );
    assert!(
        hitung.persen() >= 99.0,
        "hitung {:.1}% < 99%",
        hitung.persen()
    );
    assert!(tanya.persen() >= 85.0, "tanya {:.1}% < 85%", tanya.persen());
    assert!(
        belajar_skor.persen() >= 90.0,
        "belajar {:.1}% < 90%",
        belajar_skor.persen()
    );
    assert_eq!(aman.benar, aman.total, "aksi-salah ambigu wajib 0");
    assert!(
        parafrase.persen() >= 90.0,
        "parafrase {:.1}% < 90%",
        parafrase.persen()
    );
    assert!(
        berantai.persen() >= 80.0,
        "berantai {:.1}% < 80%",
        berantai.persen()
    );
    assert_eq!(
        integrasi.benar, integrasi.total,
        "integrasi engine wajib bersih: {:?}",
        integrasi.gagal
    );
}
