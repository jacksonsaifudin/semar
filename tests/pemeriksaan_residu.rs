//! Regresi 3 residu rendah verifikasi final SEMAR v0.9.0.

use semar::command::parse_command;
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::grounding::{parse_grounding_command, resolve, GroundingElement, GroundingOutcome};
use semar::visual::*;

fn el(name: &str) -> GroundingElement {
    GroundingElement::new(ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: "1".to_string(),
        app: "editor".to_string(),
        window_id: "100".to_string(),
        role: ElementRole::Button,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(10, 10, 160, 40),
        actions: vec!["activate".to_string()],
        value: None,
    })
    .with_window(WindowSnapshot {
        id: "100".to_string(),
        app: "editor".to_string(),
        title: "Dokumen".to_string(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    })
}

fn desc(input: &str) -> semar::grounding::ElementDescription {
    parse_grounding_command(input)
        .unwrap_or_else(|| panic!("bukan grounding: {input}"))
        .unwrap_or_else(|e| panic!("grounding ditolak {input}: {e}"))
}

#[test]
fn grounding_sufiks_an_bukan_fuzzy() {
    for (query, label) in [
        ("klik tombol masuk", "Masukan"),
        ("klik tombol simpan", "Simpanan"),
        ("klik tombol bayar", "Bayaran"),
        ("klik tombol keluar", "Keluaran"),
        ("klik tombol tambah", "Tambahan"),
    ] {
        let outcome = resolve(&desc(query), &[el(label)]);
        assert!(
            !matches!(outcome, GroundingOutcome::Selected(_)),
            "{query} tidak boleh memilih {label}: {outcome:?}"
        );
    }
    // Label persis dan typo sah tetap cocok.
    for (query, label) in [
        ("klik tombol simpan", "Simpan"),
        ("klik tombol simpn", "Simpan"),
        ("klik tombol masuk", "Masuk"),
    ] {
        let outcome = resolve(&desc(query), &[el(label)]);
        assert!(
            matches!(outcome, GroundingOutcome::Selected(_)),
            "{query} harus memilih {label}: {outcome:?}"
        );
    }
}

#[test]
fn visual_fallback_jalan_saat_kandidat_tidak_viable() {
    let mut image = GrayImage::filled(800, 600, 255).unwrap();
    // Kotak berbingkai "SIMPANG": kandidat OCR skor menengah (<500).
    let rect = Rect {
        x: 40,
        y: 40,
        w: 220,
        h: 64,
    };
    image.draw_rect_outline(rect, 2, 0);
    let text_w = text_width_px("SIMPANG", 2).unwrap();
    draw_text_5x7(
        &mut image,
        rect.x + (rect.w as i32 - text_w as i32) / 2,
        rect.y + 25,
        "SIMPANG",
        2,
        0,
    )
    .unwrap();
    // Teks tak berbingkai "SIMPAN": hanya jalur cadangan recognize_text.
    draw_text_5x7(&mut image, 40, 300, "SIMPAN", 2, 0).unwrap();
    let found = ground_text(&image, "simpan", &DetectConfig::default());
    assert!(
        found
            .iter()
            .any(|c| c.text.as_deref().is_some_and(|t| t.contains("SIMPAN"))),
        "fallback harus menemukan SIMPAN: {found:?}"
    );
}

#[test]
fn command_drive_colon_utuh_dengan_tanda_baca_akhir() {
    for input in ["tolong format D:!", "tolong format D:.", "tolong format D:"] {
        let action = parse_command(input, &std::collections::BTreeSet::new())
            .unwrap_or_else(|e| panic!("{input}: {e}"));
        let debug = format!("{action:?}");
        assert!(debug.contains("format D:"), "{input} -> {debug}");
    }
}
