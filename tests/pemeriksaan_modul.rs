//! Regresi residu verifikasi modul tersisa SEMAR v0.9.0.

use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::grounding::{parse_grounding_command, resolve, GroundingElement, GroundingOutcome};
use semar::memory_temporal::{ProfileKind, TemporalMemory};
use semar::persist::{contains_secret, redact_secrets};
use semar::routing::redact_sensitive;
use semar::visual::*;

fn el(id: &str, name: &str, x: i32) -> GroundingElement {
    GroundingElement::new(ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "editor".to_string(),
        window_id: "100".to_string(),
        role: ElementRole::Button,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, 10, 160, 40),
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
fn grounding_substring_tengah_kata_tidak_mengklik() {
    for (query, label) in [
        ("klik tombol ya", "Bayar"),
        ("klik tombol ok", "Blokir"),
        ("klik tombol simpan", "Simpang Jalan"),
    ] {
        let outcome = resolve(&desc(query), &[el("1", label, 10)]);
        assert!(
            !matches!(outcome, GroundingOutcome::Selected(_)),
            "{query} tidak boleh memilih {label}: {outcome:?}"
        );
    }
    // Label persis tetap cocok.
    let outcome = resolve(&desc("klik tombol simpan"), &[el("1", "Simpan", 10)]);
    assert!(
        matches!(outcome, GroundingOutcome::Selected(_)),
        "{outcome:?}"
    );
    // Typo sah tetap cocok.
    let outcome = resolve(&desc("klik tombol simpn"), &[el("1", "Simpan", 10)]);
    assert!(
        matches!(outcome, GroundingOutcome::Selected(_)),
        "{outcome:?}"
    );
}

#[test]
fn persist_frasa_jinak_allowlist_rahasia_teredaksi() {
    for (text, secret) in [
        ("sandi wifi hunter2", "hunter2"),
        ("secret key hunter2", "hunter2"),
        ("token api hunter2", "hunter2"),
        ("password manager kudaterbang ok", "kudaterbang"),
    ] {
        let (clean, changed) = redact_secrets(text);
        assert!(changed && !clean.contains(secret), "{text} -> {clean}");
        assert!(contains_secret(text), "contains_secret {text}");
    }
    for benign in [
        "token bucket membatasi laju permintaan",
        "secret santa di kantor minggu depan",
        "sandi morse dipelajari di pramuka",
        "sandi pramuka dipelajari bersama",
        "cookie consent tampil di situs",
        "session timeout diatur lima menit",
        "password manager membantu mengingat",
    ] {
        let (clean, changed) = redact_secrets(benign);
        assert!(!changed && clean == benign, "{benign} -> {clean}");
    }
}

#[test]
fn memory_temporal_sandi_wifi_tidak_mendarat_mentah() {
    let mut mem = TemporalMemory::new();
    mem.assert_fact(
        "rumah",
        "sandi",
        "wifi hunter2",
        "rumah sandi wifi hunter2",
        100,
        100,
        1,
        ProfileKind::General,
        None,
    );
    let disk = mem.serialize_for_disk();
    assert!(!disk.contains("hunter2"), "bocor ke disk: {disk}");
}

#[test]
fn visual_ground_text_ambigu_dan_persis() {
    let mut image = GrayImage::filled(800, 400, 255).unwrap();
    for (i, label) in ["SIMPAN", "SIMPAN"].iter().enumerate() {
        let rect = Rect {
            x: 40 + i as i32 * 300,
            y: 80,
            w: 220,
            h: 64,
        };
        image.draw_rect_outline(rect, 2, 0);
        let text_w = text_width_px(label, 2).unwrap();
        draw_text_5x7(
            &mut image,
            rect.x + (rect.w.saturating_sub(text_w) / 2) as i32,
            rect.y + (rect.h.saturating_sub(GLYPH_HEIGHT * 2) / 2) as i32,
            label,
            2,
            0,
        )
        .unwrap();
    }
    assert!(
        ground_text(&image, "SIMPAN", &DetectConfig::default()).is_empty(),
        "dua tombol kembar wajib ambigu"
    );
}

#[test]
fn routing_cvc_teredaksi() {
    let clean = redact_sensitive("cvc 847");
    assert!(!clean.contains("847"), "{clean}");
}
