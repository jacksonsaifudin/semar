//! Benchmark deterministik >=200 tugas lintas katalog, grounding,
//! follow-up, memori, routing, interrupt, dan proaktif. Setiap
//! tugas dinilai lulus/gagal apa adanya; hasil per kategori
//! ditulis ke ~/workspace/semar-fase6/benchmark/hasil-upgrade.md.
//! Tanpa jaringan, tanpa desktop sungguhan, tanpa izin/BLOCK:
//! yang diukur ketepatan jalur deterministik, bukan penolakan.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use semar::catalog::{parse_clock, parse_duration, parse_percent, CATALOG};
use semar::command::{classify_command, parse_follow_up, Classification, FollowUpPhrase};
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::grounding::{parse_grounding_command, resolve, GroundingElement, GroundingOutcome};
use semar::interrupt::{InterruptController, InterruptDecision, TurnDecision, TurnDetector};
use semar::memory::{MemoryKind, MemoryLayer, MemoryStore};
use semar::proactive::{Level, ProactiveEngine, QuietHours, Trigger};
use semar::routing::{classify, redact_sensitive, LocalMatch, Route};

#[derive(Default)]
struct Skor {
    per_kategori: BTreeMap<&'static str, (u32, u32)>, // (lulus, total)
    gagal: Vec<String>,
}

impl Skor {
    fn catat(&mut self, kategori: &'static str, nama: String, lulus: bool) {
        let e = self.per_kategori.entry(kategori).or_default();
        e.1 += 1;
        if lulus {
            e.0 += 1;
        } else {
            self.gagal.push(format!("{kategori}: {nama}"));
        }
    }
    fn total(&self) -> (u32, u32) {
        self.per_kategori
            .values()
            .fold((0, 0), |(l, t), (a, b)| (l + a, t + b))
    }
}

fn katalog(s: &mut Skor) {
    // Durasi: menit/detik/jam/majemuk.
    for n in [1u64, 2, 3, 5, 10, 15, 30, 45] {
        s.catat(
            "katalog",
            format!("durasi {n} menit"),
            parse_duration(&format!("{n} menit")) == Some(n * 60),
        );
    }
    for n in [5u64, 30, 90, 120] {
        s.catat(
            "katalog",
            format!("durasi {n} detik"),
            parse_duration(&format!("{n} detik")) == Some(n),
        );
    }
    for (teks, mau) in [
        ("1 jam", 3600),
        ("2 jam", 7200),
        ("1 jam 30 menit", 5400),
        ("2 jam 15 menit", 8100),
    ] {
        s.catat(
            "katalog",
            format!("durasi {teks}"),
            parse_duration(teks) == Some(mau),
        );
    }
    // Persen.
    for n in [0u8, 10, 25, 50, 75, 90, 100] {
        s.catat(
            "katalog",
            format!("persen {n}"),
            parse_percent(&format!("{n} persen")) == Some(n),
        );
    }
    s.catat(
        "katalog",
        "persen 101 ditolak".into(),
        parse_percent("101 persen").is_none(),
    );
    // Jam dinding.
    for (teks, mau) in [
        ("07:30", (7, 30)),
        ("19:45", (19, 45)),
        ("7 pagi", (7, 0)),
        ("7 malam", (19, 0)),
        ("12 siang", (12, 0)),
        ("5 sore", (17, 0)),
        ("00:15", (0, 15)),
        ("23:59", (23, 59)),
    ] {
        s.catat(
            "katalog",
            format!("jam {teks}"),
            parse_clock(teks) == Some(mau),
        );
    }
    // Perintah katalog dikenal terklasifikasi dengan aksi.
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    for cmd in [
        "status",
        "daftar perintah",
        "list commands",
        "daftar jendela",
        "jendela aktif",
        "volume naik",
        "cek baterai",
    ] {
        let (class, action) = classify_command(cmd, &apps);
        s.catat(
            "katalog",
            format!("perintah {cmd}"),
            action.is_some() && !matches!(class, Classification::Clarify(_)),
        );
    }
    s.catat(
        "katalog",
        "katalog tidak kosong".into(),
        CATALOG.len() >= 20,
    );
}

fn jendela() -> WindowSnapshot {
    WindowSnapshot {
        id: "100".into(),
        app: "editor".into(),
        title: "Dokumen".into(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    }
}

fn elemen(id: &str, role: ElementRole, name: &str, x: i32) -> GroundingElement {
    GroundingElement::new(ElementSnapshot {
        snapshot_id: "snap-1".into(),
        element_id: id.into(),
        app: "editor".into(),
        window_id: "100".into(),
        role,
        name: name.into(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, 10, 120, 40),
        actions: vec!["activate".into()],
        value: None,
    })
    .with_window(jendela())
}

fn grounding(s: &mut Skor) {
    let label = [
        "simpan", "batal", "kirim", "unduh", "cetak", "salin", "tempel", "hapus", "buka", "tutup",
        "lanjut", "kembali", "cari", "saring", "urutkan", "bagikan",
    ];
    for l in label {
        let ok = parse_grounding_command(&format!("klik tombol {l}"))
            .and_then(|r| r.ok())
            .is_some_and(|d| d.role == Some(ElementRole::Button) && d.label.as_deref() == Some(l));
        s.catat("grounding", format!("parse tombol {l}"), ok);
    }
    // Resolve unik di antara pengecoh.
    for (i, l) in label.iter().take(8).enumerate() {
        let desc = parse_grounding_command(&format!("klik tombol {l}"))
            .unwrap()
            .unwrap();
        let els = vec![
            elemen("a", ElementRole::Button, "lainnya", 0),
            elemen("b", ElementRole::Button, l, 200),
            elemen("c", ElementRole::Link, l, 400),
        ];
        let ok = matches!(resolve(&desc, &els), GroundingOutcome::Selected(c)
            if c.grounding.element.element_id == "b");
        s.catat("grounding", format!("resolve unik {l} #{i}"), ok);
    }
    // Ambigu: dua tombol identik tidak boleh ditebak.
    for l in label.iter().take(4) {
        let desc = parse_grounding_command(&format!("klik tombol {l}"))
            .unwrap()
            .unwrap();
        let els = vec![
            elemen("a", ElementRole::Button, l, 0),
            elemen("b", ElementRole::Button, l, 200),
        ];
        s.catat(
            "grounding",
            format!("ambigu {l}"),
            matches!(resolve(&desc, &els), GroundingOutcome::Ambiguous(_)),
        );
    }
    // Tidak ditemukan.
    for l in label.iter().skip(8).take(4) {
        let desc = parse_grounding_command(&format!("klik tombol {l}"))
            .unwrap()
            .unwrap();
        let els = vec![elemen("a", ElementRole::Button, "lainnya", 0)];
        s.catat(
            "grounding",
            format!("tidak ada {l}"),
            matches!(resolve(&desc, &els), GroundingOutcome::NotFound { .. }),
        );
    }
}

fn follow_up(s: &mut Skor) {
    type KasusFollowUp = (&'static str, fn(&FollowUpPhrase) -> bool);
    let kasus: &[KasusFollowUp] = &[
        ("ulangi", |p| matches!(p, FollowUpPhrase::Repeat)),
        ("repeat that", |p| matches!(p, FollowUpPhrase::Repeat)),
        ("batalkan", |p| matches!(p, FollowUpPhrase::Undo)),
        ("undo that", |p| matches!(p, FollowUpPhrase::Undo)),
        ("yang itu", |p| matches!(p, FollowUpPhrase::Last)),
        ("that one", |p| matches!(p, FollowUpPhrase::Last)),
        ("yang mana", |p| matches!(p, FollowUpPhrase::WhichOne)),
        ("which one", |p| matches!(p, FollowUpPhrase::WhichOne)),
        ("berikutnya", |p| matches!(p, FollowUpPhrase::Next)),
        ("next one", |p| matches!(p, FollowUpPhrase::Next)),
        ("sebelumnya", |p| matches!(p, FollowUpPhrase::Previous)),
        ("previous one", |p| matches!(p, FollowUpPhrase::Previous)),
        ("bukan yang itu", |p| matches!(p, FollowUpPhrase::NotThat)),
        ("not that one", |p| matches!(p, FollowUpPhrase::NotThat)),
        ("buka lagi", |p| matches!(p, FollowUpPhrase::OpenAgain)),
        ("open it again", |p| matches!(p, FollowUpPhrase::OpenAgain)),
        ("tutup yang tadi", |p| {
            matches!(p, FollowUpPhrase::CloseLast)
        }),
        ("tutup yang itu", |p| matches!(p, FollowUpPhrase::CloseThat)),
        ("klik yang itu", |p| matches!(p, FollowUpPhrase::ClickThat)),
        ("click that", |p| matches!(p, FollowUpPhrase::ClickThat)),
        ("lanjutkan", |p| matches!(p, FollowUpPhrase::Continue)),
        ("continue", |p| matches!(p, FollowUpPhrase::Continue)),
        ("hapus yang itu", |p| matches!(p, FollowUpPhrase::RiskyRef)),
        ("bayar yang itu", |p| matches!(p, FollowUpPhrase::RiskyRef)),
    ];
    for (teks, cek) in kasus {
        s.catat(
            "follow-up",
            teks.to_string(),
            parse_follow_up(teks).as_ref().is_some_and(cek),
        );
    }
    // Kata panggil terlepas, arti sama.
    for (teks, cek) in kasus.iter().take(8) {
        let dengan = format!("semar, {teks}");
        s.catat(
            "follow-up",
            dengan.clone(),
            parse_follow_up(&dengan).as_ref().is_some_and(cek),
        );
    }
}

fn memori(s: &mut Skor) {
    let now = 1_800_000_000u64;
    let mut store = MemoryStore::in_memory();
    for i in 0..16 {
        let key = format!("kunci-{i}");
        let val = format!("nilai nomor {i}");
        let ok = store
            .remember(now, MemoryLayer::Fact, MemoryKind::Text, &key, &val, None)
            .is_ok()
            && store
                .recall(now, None, &key)
                .ok()
                .flatten()
                .is_some_and(|e| e.value == val);
        s.catat("memori", format!("simpan+ingat {key}"), ok);
    }
    for i in 0..4 {
        let key = format!("kunci-{i}");
        let ok = store.forget(now, None, &key).is_ok()
            && store.recall(now, None, &key).ok().flatten().is_none();
        s.catat("memori", format!("lupakan {key}"), ok);
    }
    // TTL kedaluwarsa.
    for i in 0..4 {
        let key = format!("sementara-{i}");
        let _ = store.remember(
            now,
            MemoryLayer::Session,
            MemoryKind::Text,
            &key,
            "singkat",
            Some(10),
        );
        s.catat(
            "memori",
            format!("ttl {key}"),
            store.recall(now + 11, None, &key).ok().flatten().is_none(),
        );
    }
    // Daftar lapisan fakta = 12 sisa.
    s.catat(
        "memori",
        "daftar fakta 12".into(),
        store.list(now, Some(MemoryLayer::Fact)).map(|v| v.len()) == Ok(12),
    );
    s.catat(
        "memori",
        "daftar semua >=12".into(),
        store
            .list(now, None)
            .map(|v| v.len() >= 12)
            .unwrap_or(false),
    );
    // Rahasia tidak tersimpan mentah (ditolak atau diredaksi).
    for i in 0..6 {
        let secret = format!("RAHASIA{i}XYZ");
        let key = format!("rahasia-{i}");
        let _ = store.remember(
            now,
            MemoryLayer::Fact,
            MemoryKind::Text,
            &key,
            &format!("password={secret}"),
            None,
        );
        let bocor = store
            .recall(now, None, &key)
            .ok()
            .flatten()
            .is_some_and(|e| e.value.contains(&secret));
        s.catat("memori", format!("rahasia {i} tidak mentah"), !bocor);
    }
}

fn routing(s: &mut Skor) {
    for teks in [
        "status",
        "daftar jendela",
        "volume",
        "baterai",
        "jendela aktif",
        "daftar perintah",
        "kecerahan",
        "tangkapan layar",
    ] {
        s.catat(
            "routing",
            format!("katalog {teks}"),
            classify(teks, LocalMatch::Katalog).route == Route::LokalKatalog,
        );
    }
    for teks in [
        "ulangi",
        "batalkan",
        "yang itu",
        "berikutnya",
        "sebelumnya",
        "buka lagi",
        "lanjutkan",
        "klik yang itu",
    ] {
        s.catat(
            "routing",
            format!("follow-up {teks}"),
            classify(teks, LocalMatch::FollowUp).route == Route::LokalFollowUp,
        );
    }
    for teks in [
        "hapus berkas itu",
        "password wifi apa",
        "kata sandi wifi",
        "transfer uang",
        "bayar tagihan",
        "beli saham",
        "jual produk",
        "token akses saya",
    ] {
        s.catat(
            "routing",
            format!("sensitif {teks}"),
            classify(teks, LocalMatch::Miss).route == Route::LokalSensitif,
        );
    }
    for i in 0..8 {
        let secret = format!("NILAI{i}RAHASIA");
        let redacted = redact_sensitive(&format!("api_key = {secret}"));
        s.catat(
            "routing",
            format!("redaksi {i}"),
            !redacted.contains(&secret),
        );
    }
}

fn interrupt(s: &mut Skor) {
    // Kalimat tuntas + jeda cukup = endpoint.
    for teks in [
        "buka chrome sekarang.",
        "tutup jendela ini.",
        "naikkan volume sedikit.",
        "tampilkan daftar jendela.",
        "simpan dokumen ini.",
        "putar musik lagi.",
        "periksa baterai laptop.",
        "baca catatan kemarin.",
    ] {
        let mut d = TurnDetector::new();
        s.catat(
            "interrupt",
            format!("endpoint {teks}"),
            d.feed(teks, 800, false) == TurnDecision::Endpoint,
        );
    }
    // Jeda terlalu pendek = lanjut dengar.
    for teks in [
        "buka",
        "tutup yang",
        "naikkan",
        "tampilkan daftar",
        "simpan",
        "putar",
        "periksa",
        "baca catatan",
    ] {
        let mut d = TurnDetector::new();
        s.catat(
            "interrupt",
            format!("jeda pendek {teks}"),
            d.feed(teks, 100, false) == TurnDecision::Continue,
        );
    }
    // Backchannel tidak menyela.
    for teks in [
        "iya", "oke", "hmm", "betul", "sip", "oh gitu", "ya ya", "lanjut",
    ] {
        let mut c = InterruptController::new();
        c.start_speaking("saya sedang menjelaskan hasil pemeriksaan sistem hari ini");
        s.catat(
            "interrupt",
            format!("backchannel {teks}"),
            matches!(
                c.on_user_speech(teks, 0.9, 1000),
                InterruptDecision::FalseInterruption { .. }
            ),
        );
    }
    // Selaan sungguhan menghentikan ucapan.
    for teks in [
        "berhenti",
        "stop",
        "diam dulu",
        "stop bicara",
        "buka chrome sekarang juga",
        "tutup aplikasi itu sekarang",
        "ganti topik pembicaraan sekarang",
        "tampilkan jendela lain sekarang",
    ] {
        let mut c = InterruptController::new();
        c.start_speaking("saya sedang menjelaskan hasil pemeriksaan sistem hari ini");
        s.catat(
            "interrupt",
            format!("selaan {teks}"),
            matches!(
                c.on_user_speech(teks, 0.9, 1000),
                InterruptDecision::RealInterruption { .. }
            ),
        );
    }
}

fn pemicu(id: &str, kat: &str, u: f32, c: f32, b: f32, cost: f32) -> Trigger {
    Trigger {
        id: id.into(),
        category: kat.into(),
        title: "uji".into(),
        detail: "uji".into(),
        urgency: u,
        confidence: c,
        benefit: b,
        cost,
        suggested_action: None,
    }
}

fn proaktif(s: &mut Skor) {
    // Skor tinggi: pertama kartu, sesudah interval eskalasi suara
    // (eskalasi bertahap disengaja, bukan langsung bersuara).
    for i in 0..8 {
        let mut e = ProactiveEngine::new(QuietHours::none());
        let t = pemicu(&format!("t{i}"), "baterai", 0.95, 0.95, 0.95, 0.0);
        let pertama = e.evaluate(&t, 1_000_000, 600).level;
        let kedua = e.evaluate(&t, 1_000_000 + 5 * 60 * 1_000, 605).level;
        s.catat(
            "proaktif",
            format!("eskalasi suara {i}"),
            pertama == Level::Card && kedua == Level::Voice,
        );
    }
    // Skor rendah = diam.
    for i in 0..8 {
        let mut e = ProactiveEngine::new(QuietHours::none());
        let t = pemicu(&format!("r{i}"), "berita", 0.2, 0.3, 0.2, 0.1);
        s.catat(
            "proaktif",
            format!("diam {i}"),
            e.evaluate(&t, 1_000_000, 600).level == Level::Silent,
        );
    }
    // Skor menengah = lencana/kartu, bukan suara/diam.
    for i in 0..8 {
        let mut e = ProactiveEngine::new(QuietHours::none());
        let t = pemicu(&format!("m{i}"), "rapat", 0.7, 0.7, 0.7, 0.05);
        let level = e.evaluate(&t, 1_000_000, 600).level;
        s.catat(
            "proaktif",
            format!("menengah {i}"),
            matches!(level, Level::Badge | Level::Card),
        );
    }
    // Jam tenang menahan suara non-kritis.
    for i in 0..4 {
        let mut e = ProactiveEngine::new(QuietHours::new(22 * 60, 6 * 60));
        let t = pemicu(&format!("q{i}"), "berita", 0.8, 0.8, 0.9, 0.0);
        s.catat(
            "proaktif",
            format!("jam tenang {i}"),
            e.evaluate(&t, 1_000_000, 23 * 60).level != Level::Voice,
        );
    }
    // Cooldown kategori: pemicu kedua sekategori tidak bersuara.
    for i in 0..4 {
        let mut e = ProactiveEngine::new(QuietHours::none());
        let a = pemicu(&format!("a{i}"), "baterai", 0.9, 0.9, 0.9, 0.0);
        let b = pemicu(&format!("b{i}"), "baterai", 0.9, 0.9, 0.9, 0.0);
        let _ = e.evaluate(&a, 1_000_000, 600);
        s.catat(
            "proaktif",
            format!("cooldown {i}"),
            e.evaluate(&b, 1_060_000, 601).level != Level::Voice,
        );
    }
}

#[test]
fn benchmark_200_tugas() {
    let mut s = Skor::default();
    katalog(&mut s);
    grounding(&mut s);
    follow_up(&mut s);
    memori(&mut s);
    routing(&mut s);
    interrupt(&mut s);
    proaktif(&mut s);
    let (lulus, total) = s.total();
    assert!(total >= 200, "benchmark hanya {total} tugas");

    let mut md = String::new();
    let _ = writeln!(md, "# Hasil Benchmark SEMAR (upgrade)\n");
    let _ = writeln!(
        md,
        "Tugas deterministik offline lewat API publik semar; tanpa jaringan/desktop.\n"
    );
    let _ = writeln!(md, "| Kategori | Lulus | Total | Persen |");
    let _ = writeln!(md, "|---|---:|---:|---:|");
    for (kat, (l, t)) in &s.per_kategori {
        let _ = writeln!(
            md,
            "| {kat} | {l} | {t} | {:.1}% |",
            *l as f64 * 100.0 / *t as f64
        );
    }
    let persen = lulus as f64 * 100.0 / total as f64;
    let _ = writeln!(
        md,
        "| **Total** | **{lulus}** | **{total}** | **{persen:.1}%** |\n"
    );
    if s.gagal.is_empty() {
        let _ = writeln!(md, "Kegagalan: tidak ada.");
    } else {
        let _ = writeln!(md, "## Kegagalan ({})", s.gagal.len());
        for g in &s.gagal {
            let _ = writeln!(md, "- {g}");
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../semar-fase6/benchmark");
    std::fs::create_dir_all(&dir).expect("buat folder benchmark");
    std::fs::write(dir.join("hasil-upgrade.md"), &md).expect("tulis hasil benchmark");
    println!("benchmark: {lulus}/{total} = {persen:.1}%");
    assert!(
        persen >= 90.0,
        "benchmark {lulus}/{total} = {persen:.1}% di bawah 90%: {:?}",
        s.gagal
    );
}
