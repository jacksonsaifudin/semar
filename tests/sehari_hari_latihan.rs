// Regresi penalaran sehari-hari, uang, jadwal, dan pengetahuan dasar.
use semar::hitung::jawab_hitung;

fn jawab(q: &str) -> String {
    jawab_hitung(q).map(|h| h.jawaban).unwrap_or_default()
}

#[test]
fn jadwal_dan_uang_majemuk() {
    assert!(jawab("Sekarang pukul 22.45. Berapa menit lagi sampai tengah malam?").contains("75"));
    assert!(jawab("Kelas yoga 17.45 sampai 19.05. Berapa menit durasinya?").contains("80"));
    assert!(jawab(
        "Bus datang tiap 18 menit. Bus terakhir datang pukul 08.12. Pukul berapa bus berikutnya?"
    )
    .contains("08.30"));
    assert!(jawab("Sinta membeli 3 buku tulis @Rp12.500 dan 2 pulpen @Rp7.500. Berapa rupiah total belanjanya?").contains("52.500"));
    assert!(jawab("Dua kg gula Rp34.000 dan tiga liter minyak Rp51.000. Berapa rupiah harga 1 kg gula ditambah 1 liter minyak?").contains("34.000"));
    assert!(jawab("Tiga pekerja menyelesaikan pengecatan dalam 8 hari dengan laju sama. Bila pekerja menjadi 6 orang, berapa hari pekerjaan yang sama selesai?").contains('4'));
    assert!(jawab("Jika 5 Januari 2027 hari Selasa, 10 hari kemudian hari apa?").contains("Jumat"));
    assert!(jawab("Sebuah paket dikirim 28 Januari 2027 dan tiba 10 hari kemudian. Tanggal berapa paket itu tiba?").contains("7 Februari 2027"));
    assert!(jawab("Perhatikan pola bangun: segitiga, segiempat, segilima, segienam, ... Bangun berikutnya menurut jumlah sisi apa?").contains("segitujuh"));
}

#[test]
fn planet_cincin_bukan_recall() {
    assert!(
        semar::memory::recall_question_key("Planet yang terkenal dengan cincin besarnya apa?")
            .is_none()
    );
    assert!(semar::memory::parse_memory_command(
        "Planet yang terkenal dengan cincin besarnya apa?"
    )
    .is_none());
}

#[test]
fn planet_cincin_dijawab_pengetahuan() {
    let dir = std::env::temp_dir().join(format!("semar-planet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sandbox = semar::sandbox::Sandbox::open(&dir.join("sandbox")).unwrap();
    let engine = semar::engine::Engine::new(
        sandbox,
        std::collections::BTreeMap::new(),
        Box::new(semar::engine::SystemLauncher),
    )
    .unwrap();
    let out = engine.handle_command("Planet yang terkenal dengan cincin besarnya apa?");
    assert!(out.message.contains("Saturnus"), "{}", out.message);
}
