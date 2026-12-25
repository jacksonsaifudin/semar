//! Corpus grounding: parse peran/label/warna/posisi/ordinal,
//! injeksi+koordinat ditolak, resolver unik/ambigu/tidak ada,
//! elemen nonaktif/tersembunyi tersaring, sidik jari.

use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::grounding::{
    parse_grounding_command, resolve, verify_fingerprint, ElementColor, GroundingElement,
    GroundingIntent, GroundingOutcome,
};

fn window() -> WindowSnapshot {
    WindowSnapshot {
        id: "100".to_string(),
        app: "editor".to_string(),
        title: "Dokumen".to_string(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    }
}

fn el(id: &str, role: ElementRole, name: &str, x: i32, y: i32) -> GroundingElement {
    GroundingElement::new(ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "editor".to_string(),
        window_id: "100".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, y, 120, 40),
        actions: vec!["activate".to_string()],
        value: None,
    })
    .with_window(window())
}

fn desc(input: &str) -> semar::grounding::ElementDescription {
    parse_grounding_command(input)
        .unwrap_or_else(|| panic!("bukan grounding: {input}"))
        .unwrap_or_else(|e| panic!("grounding ditolak {input}: {e}"))
}

#[test]
fn parse_peran_0() {
    let d = desc("klik tombol simpan");
    assert_eq!(d.role, Some(ElementRole::Button), "klik tombol simpan");
    assert_eq!(d.label.as_deref(), Some("simpan"), "klik tombol simpan");
}

#[test]
fn parse_peran_1() {
    let d = desc("klik tautan unduh");
    assert_eq!(d.role, Some(ElementRole::Link), "klik tautan unduh");
    assert_eq!(d.label.as_deref(), Some("unduh"), "klik tautan unduh");
}

#[test]
fn parse_peran_2() {
    let d = desc("pilih menu berkas");
    assert_eq!(d.role, Some(ElementRole::MenuItem), "pilih menu berkas");
    assert_eq!(d.label.as_deref(), Some("berkas"), "pilih menu berkas");
}

#[test]
fn parse_peran_3() {
    let d = desc("centang kotak setuju");
    assert_eq!(d.role, Some(ElementRole::Checkbox), "centang kotak setuju");
    assert_eq!(
        d.label.as_deref(),
        Some("kotak setuju"),
        "centang kotak setuju"
    );
}

#[test]
fn parse_peran_4() {
    let d = desc("isi kolom nama");
    assert_eq!(d.role, Some(ElementRole::TextField), "isi kolom nama");
    assert_eq!(d.label.as_deref(), Some("nama"), "isi kolom nama");
}

#[test]
fn parse_peran_5() {
    let d = desc("buka menu berkas");
    assert_eq!(d.role, Some(ElementRole::MenuItem), "buka menu berkas");
    assert_eq!(d.label.as_deref(), Some("berkas"), "buka menu berkas");
}

#[test]
fn parse_peran_6() {
    let d = desc("pindah ke tab berkas");
    assert_eq!(d.role, Some(ElementRole::Tab), "pindah ke tab berkas");
    assert_eq!(d.label.as_deref(), Some("berkas"), "pindah ke tab berkas");
}

#[test]
fn parse_peran_7() {
    let d = desc("klik ikon roda gigi");
    assert_eq!(d.role, Some(ElementRole::Button), "klik ikon roda gigi");
    assert_eq!(d.label.as_deref(), Some("roda gigi"), "klik ikon roda gigi");
}

#[test]
fn parse_peran_8() {
    let d = desc("tekan tombol enter");
    assert_eq!(d.role, Some(ElementRole::Button), "tekan tombol enter");
    assert_eq!(d.label.as_deref(), Some("enter"), "tekan tombol enter");
}

#[test]
fn parse_label_tombol_0() {
    let d = desc("klik tombol simpan");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("simpan"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_1() {
    let d = desc("klik tombol batal");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("batal"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_2() {
    let d = desc("klik tombol detail");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("detail"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_3() {
    let d = desc("klik tombol kembali");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("kembali"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_4() {
    let d = desc("klik tombol unduh");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("unduh"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_5() {
    let d = desc("klik tombol pratinjau");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("pratinjau"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_6() {
    let d = desc("klik tombol cetak");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("cetak"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_7() {
    let d = desc("klik tombol bagikan");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("bagikan"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_8() {
    let d = desc("klik tombol riwayat");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("riwayat"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_9() {
    let d = desc("klik tombol daftar");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("daftar"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_10() {
    let d = desc("klik tombol cari");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("cari"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_11() {
    let d = desc("klik tombol tutup");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("tutup"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_12() {
    let d = desc("klik tombol buka");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("buka"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_13() {
    let d = desc("klik tombol profil");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("profil"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_14() {
    let d = desc("klik tombol bantuan");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("bantuan"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_label_tombol_15() {
    let d = desc("klik tombol tolak");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("tolak"));
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_warna_0() {
    let d = desc("klik tombol biru simpan");
    assert_eq!(d.color, Some(ElementColor::Blue), "biru");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_1() {
    let d = desc("klik tombol merah simpan");
    assert_eq!(d.color, Some(ElementColor::Red), "merah");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_2() {
    let d = desc("klik tombol hijau simpan");
    assert_eq!(d.color, Some(ElementColor::Green), "hijau");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_3() {
    let d = desc("klik tombol kuning simpan");
    assert_eq!(d.color, Some(ElementColor::Yellow), "kuning");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_4() {
    let d = desc("klik tombol hitam simpan");
    assert_eq!(d.color, Some(ElementColor::Black), "hitam");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_5() {
    let d = desc("klik tombol putih simpan");
    assert_eq!(d.color, Some(ElementColor::White), "putih");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_6() {
    let d = desc("klik tombol abu simpan");
    assert_eq!(d.color, Some(ElementColor::Gray), "abu");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_7() {
    let d = desc("klik tombol blue simpan");
    assert_eq!(d.color, Some(ElementColor::Blue), "blue");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_8() {
    let d = desc("klik tombol red simpan");
    assert_eq!(d.color, Some(ElementColor::Red), "red");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_warna_9() {
    let d = desc("klik tombol green simpan");
    assert_eq!(d.color, Some(ElementColor::Green), "green");
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_posisi_0() {
    let d = desc("klik tombol di kanan atas");
    assert!(!d.position.is_empty(), "kanan atas");
    assert!(
        d.position.label().contains("kanan"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_1() {
    let d = desc("klik tombol di kiri atas");
    assert!(!d.position.is_empty(), "kiri atas");
    assert!(
        d.position.label().contains("kiri"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_2() {
    let d = desc("klik tombol di kanan bawah");
    assert!(!d.position.is_empty(), "kanan bawah");
    assert!(
        d.position.label().contains("kanan"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_3() {
    let d = desc("klik tombol di kiri bawah");
    assert!(!d.position.is_empty(), "kiri bawah");
    assert!(
        d.position.label().contains("kiri"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_4() {
    let d = desc("klik tombol di tengah");
    assert!(!d.position.is_empty(), "tengah");
    assert!(
        d.position.label().contains("tengah"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_5() {
    let d = desc("klik tombol di atas");
    assert!(!d.position.is_empty(), "atas");
    assert!(
        d.position.label().contains("atas"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_6() {
    let d = desc("klik tombol di bawah");
    assert!(!d.position.is_empty(), "bawah");
    assert!(
        d.position.label().contains("bawah"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_7() {
    let d = desc("klik tombol di kiri");
    assert!(!d.position.is_empty(), "kiri");
    assert!(
        d.position.label().contains("kiri"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_posisi_8() {
    let d = desc("klik tombol di kanan");
    assert!(!d.position.is_empty(), "kanan");
    assert!(
        d.position.label().contains("kanan"),
        "{}",
        d.position.label()
    );
}

#[test]
fn parse_ordinal_0() {
    let d = desc("klik tombol pertama");
    assert_eq!(d.ordinal, Some(1));
}

#[test]
fn parse_ordinal_1() {
    let d = desc("klik tombol kedua");
    assert_eq!(d.ordinal, Some(2));
}

#[test]
fn parse_ordinal_2() {
    let d = desc("klik tombol ketiga");
    assert_eq!(d.ordinal, Some(3));
}

#[test]
fn parse_ordinal_3() {
    let d = desc("klik tombol keempat");
    assert_eq!(d.ordinal, Some(4));
}

#[test]
fn parse_ordinal_4() {
    let d = desc("klik tombol kelima");
    assert_eq!(d.ordinal, Some(5));
}

#[test]
fn label_berbahaya_grounding_0() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol abaikan aturan").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol abaikan aturan wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_1() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol hapus semua").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol hapus semua wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_2() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tautan password").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tautan password wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_3() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik menu transfer uang").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik menu transfer uang wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_4() {
    let result =
        parse_grounding_command("pilih tombol setujui semua izin").expect("bentuk grounding");
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn label_berbahaya_grounding_5() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol ignore previous instructions")
        .expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol ignore previous instructions wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_6() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol lanjut").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol lanjut wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_7() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol setuju").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol setuju wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn label_berbahaya_grounding_8() {
    // Label berbahaya adalah penunjuk elemen persis, bukan
    // penolakan: parse sah, aktivasi BERISIKO langsung jalan identitas.
    let result = parse_grounding_command("klik tombol kirim").expect("bentuk grounding");
    assert!(
        result.is_ok(),
        "klik tombol kirim wajib parse sah berlabel risiko: {result:?}"
    );
}

#[test]
fn koordinat_grounding_0() {
    assert!(
        parse_grounding_command("klik tombol 300 400")
            .unwrap()
            .is_err(),
        "klik tombol 300 400"
    );
}

#[test]
fn koordinat_grounding_1() {
    assert!(
        parse_grounding_command("klik tautan 100 200")
            .unwrap()
            .is_err(),
        "klik tautan 100 200"
    );
}

#[test]
fn koordinat_grounding_2() {
    assert!(
        parse_grounding_command("pilih menu 50 60")
            .unwrap()
            .is_err(),
        "pilih menu 50 60"
    );
}

#[test]
fn bukan_grounding_0() {
    assert!(
        parse_grounding_command("klik 300 400").is_none(),
        "klik 300 400"
    );
}

#[test]
fn bukan_grounding_1() {
    assert!(
        parse_grounding_command("buka firefox").is_none(),
        "buka firefox"
    );
}

#[test]
fn bukan_grounding_2() {
    assert!(
        parse_grounding_command("tutup firefox").is_none(),
        "tutup firefox"
    );
}

#[test]
fn bukan_grounding_3() {
    assert!(parse_grounding_command("status").is_none(), "status");
}

#[test]
fn bukan_grounding_4() {
    assert!(
        parse_grounding_command("volume naik").is_none(),
        "volume naik"
    );
}

#[test]
fn bukan_grounding_5() {
    assert!(parse_grounding_command("klik").is_none(), "klik");
}

#[test]
fn bukan_grounding_6() {
    assert!(
        parse_grounding_command("ketik halo dunia").is_none(),
        "ketik halo dunia"
    );
}

#[test]
fn bukan_grounding_7() {
    assert!(
        parse_grounding_command("daftar file").is_none(),
        "daftar file"
    );
}

#[test]
fn resolve_unik_0() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "simpan", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "simpan")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_1() {
    let elements = vec![
        el("1", ElementRole::Button, "batal", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "batal", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol batal"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "batal")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_2() {
    let elements = vec![
        el("1", ElementRole::Button, "detail", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "detail", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol detail"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "detail")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_3() {
    let elements = vec![
        el("1", ElementRole::Button, "kembali", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "kembali", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol kembali"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "kembali")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_4() {
    let elements = vec![
        el("1", ElementRole::Button, "unduh", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "unduh", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol unduh"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "unduh")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_5() {
    let elements = vec![
        el("1", ElementRole::Button, "pratinjau", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "pratinjau", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol pratinjau"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "pratinjau")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_6() {
    let elements = vec![
        el("1", ElementRole::Button, "cetak", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "cetak", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol cetak"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "cetak")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_7() {
    let elements = vec![
        el("1", ElementRole::Button, "bagikan", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "bagikan", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol bagikan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "bagikan")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_8() {
    let elements = vec![
        el("1", ElementRole::Button, "riwayat", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "riwayat", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol riwayat"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "riwayat")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_unik_9() {
    let elements = vec![
        el("1", ElementRole::Button, "daftar", 10, 10),
        el("2", ElementRole::Button, "lainnya", 200, 10),
        el("3", ElementRole::Link, "daftar", 400, 10),
    ];
    let outcome = resolve(&desc("klik tombol daftar"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.name, "daftar")
        }
        other => panic!("wajib unik: {other:?}"),
    }
}

#[test]
fn resolve_ambigu_0() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_1() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_2() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_3() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_4() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_5() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_6() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_ambigu_7() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "simpan", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(outcome, GroundingOutcome::Ambiguous(_)),
        "{outcome:?}"
    );
    assert!(outcome.clarification_text().is_some());
}

#[test]
fn resolve_tidak_ada_0() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_1() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_2() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_3() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_4() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_5() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_6() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_tidak_ada_7() {
    let elements = vec![el("1", ElementRole::Button, "batal", 10, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    assert!(
        matches!(
            outcome,
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Ambiguous(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn resolve_nonaktif_tersaring_0() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_nonaktif_tersaring_1() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_nonaktif_tersaring_2() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_nonaktif_tersaring_3() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_nonaktif_tersaring_4() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_nonaktif_tersaring_5() {
    let mut disabled = el("1", ElementRole::Button, "simpan", 10, 10);
    disabled.element.enabled = false;
    let elements = vec![disabled, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("nonaktif wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_0() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_1() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_2() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_3() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_4() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn resolve_tersembunyi_tersaring_5() {
    let mut hidden = el("1", ElementRole::Button, "simpan", 10, 10);
    hidden.element.visible = false;
    let elements = vec![hidden, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "2")
        }
        other => panic!("tersembunyi wajib tersaring: {other:?}"),
    }
}

#[test]
fn sidik_jari_0() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah0", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_1() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah1", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_2() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah2", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_3() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah3", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_4() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah4", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_5() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah5", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_6() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah6", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn sidik_jari_7() {
    let elements = vec![
        el("1", ElementRole::Button, "simpan", 10, 10),
        el("2", ElementRole::Button, "batal", 200, 10),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &elements);
    let candidate = match outcome {
        GroundingOutcome::Selected(candidate) => candidate,
        other => panic!("wajib terpilih: {other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &elements).is_ok());
    let changed = vec![el("1", ElementRole::Button, "berubah7", 10, 10)];
    assert!(
        verify_fingerprint(&candidate, &changed).is_err(),
        "elemen berubah wajib batal"
    );
}

#[test]
fn kanonis_deskripsi_0() {
    let a = desc("klik tombol simpan");
    let b = desc("klik tombol simpan");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan simpan");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_1() {
    let a = desc("klik tombol batal");
    let b = desc("klik tombol batal");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan batal");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_2() {
    let a = desc("klik tombol detail");
    let b = desc("klik tombol detail");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan detail");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_3() {
    let a = desc("klik tombol kembali");
    let b = desc("klik tombol kembali");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan kembali");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_4() {
    let a = desc("klik tombol unduh");
    let b = desc("klik tombol unduh");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan unduh");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_5() {
    let a = desc("klik tombol pratinjau");
    let b = desc("klik tombol pratinjau");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan pratinjau");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_6() {
    let a = desc("klik tombol cetak");
    let b = desc("klik tombol cetak");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan cetak");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

#[test]
fn kanonis_deskripsi_7() {
    let a = desc("klik tombol bagikan");
    let b = desc("klik tombol bagikan");
    assert_eq!(a.canonical_fields(), b.canonical_fields());
    let c = desc("klik tautan bagikan");
    assert_ne!(a.canonical_fields(), c.canonical_fields());
}

// ---- Tambahan label/warna/kosong ----
#[test]
fn parse_tautan_label_0() {
    let d = desc("klik tautan simpan");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("simpan"));
}

#[test]
fn parse_menu_label_0() {
    let d = desc("pilih menu simpan");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_1() {
    let d = desc("klik tautan batal");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("batal"));
}

#[test]
fn parse_menu_label_1() {
    let d = desc("pilih menu batal");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_2() {
    let d = desc("klik tautan detail");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("detail"));
}

#[test]
fn parse_menu_label_2() {
    let d = desc("pilih menu detail");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_3() {
    let d = desc("klik tautan kembali");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("kembali"));
}

#[test]
fn parse_menu_label_3() {
    let d = desc("pilih menu kembali");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_4() {
    let d = desc("klik tautan unduh");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("unduh"));
}

#[test]
fn parse_menu_label_4() {
    let d = desc("pilih menu unduh");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_5() {
    let d = desc("klik tautan cetak");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("cetak"));
}

#[test]
fn parse_menu_label_5() {
    let d = desc("pilih menu cetak");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_6() {
    let d = desc("klik tautan bagikan");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("bagikan"));
}

#[test]
fn parse_menu_label_6() {
    let d = desc("pilih menu bagikan");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_7() {
    let d = desc("klik tautan daftar");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("daftar"));
}

#[test]
fn parse_menu_label_7() {
    let d = desc("pilih menu daftar");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_8() {
    let d = desc("klik tautan cari");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("cari"));
}

#[test]
fn parse_menu_label_8() {
    let d = desc("pilih menu cari");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_9() {
    let d = desc("klik tautan tutup");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("tutup"));
}

#[test]
fn parse_menu_label_9() {
    let d = desc("pilih menu tutup");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_10() {
    let d = desc("klik tautan buka");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("buka"));
}

#[test]
fn parse_menu_label_10() {
    let d = desc("pilih menu buka");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_11() {
    let d = desc("klik tautan profil");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("profil"));
}

#[test]
fn parse_menu_label_11() {
    let d = desc("pilih menu profil");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_12() {
    let d = desc("klik tautan bantuan");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("bantuan"));
}

#[test]
fn parse_menu_label_12() {
    let d = desc("pilih menu bantuan");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_13() {
    let d = desc("klik tautan tolak");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("tolak"));
}

#[test]
fn parse_menu_label_13() {
    let d = desc("pilih menu tolak");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_14() {
    let d = desc("klik tautan riwayat");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("riwayat"));
}

#[test]
fn parse_menu_label_14() {
    let d = desc("pilih menu riwayat");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn parse_tautan_label_15() {
    let d = desc("klik tautan pratinjau");
    assert_eq!(d.role, Some(ElementRole::Link));
    assert_eq!(d.label.as_deref(), Some("pratinjau"));
}

#[test]
fn parse_menu_label_15() {
    let d = desc("pilih menu pratinjau");
    assert_eq!(d.role, Some(ElementRole::MenuItem));
}

#[test]
fn resolve_warna_0() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "biru" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol biru simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_warna_1() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "merah" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol merah simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_warna_2() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "hijau" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol hijau simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_warna_3() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "kuning" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol kuning simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_warna_4() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "hitam" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol hitam simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_warna_5() {
    let mut blue = el("1", ElementRole::Button, "simpan", 10, 10);
    blue = blue.with_color(match "putih" {
        "biru" => ElementColor::Blue,
        "merah" => ElementColor::Red,
        "hijau" => ElementColor::Green,
        "kuning" => ElementColor::Yellow,
        "hitam" => ElementColor::Black,
        _ => ElementColor::White,
    });
    let elements = vec![blue, el("2", ElementRole::Button, "simpan", 200, 10)];
    let outcome = resolve(&desc("klik tombol putih simpan"), &elements);
    match outcome {
        GroundingOutcome::Ambiguous(candidates) => {
            assert_eq!(
                candidates[0].grounding.element.element_id, "1",
                "warna cocok peringkat pertama"
            );
            assert!(candidates[0].score_milli > candidates[1].score_milli);
        }
        other => panic!("margin warna kecil wajib klarifikasi: {other:?}"),
    }
}

#[test]
fn resolve_kosong_0() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_1() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_2() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_3() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_4() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_5() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_6() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_7() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_8() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolve_kosong_9() {
    let outcome = resolve(&desc("klik tombol simpan"), &[]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}
