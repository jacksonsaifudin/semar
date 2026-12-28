//! Inventaris unsafe yang disematkan: jumlah blok dan izin per
//! berkas tidak boleh berubah diam-diam. Unsafe hanya untuk FFI
//! sistem operasi di empat berkas, tiap blok langsung jalan per-statement
//! dan berkomentar SAFETY; di tempat lain `deny(unsafe_code)`
//! berlaku (lib.rs dan lints Cargo). Angka yang sama dinyatakan
//! terbuka di SECURITY.md.

/// (nama berkas, isi, jumlah blok unsafe, jumlah izin)
const INVENTORY: &[(&str, &str, usize, usize)] = &[
    ("alias.rs", include_str!("../src/alias.rs"), 0, 0),
    (
        "avatar_data.rs",
        include_str!("../src/avatar_data.rs"),
        0,
        0,
    ),
    ("atspi.rs", include_str!("../src/atspi.rs"), 0, 0),
    ("catalog.rs", include_str!("../src/catalog.rs"), 0, 0),
    ("command.rs", include_str!("../src/command.rs"), 0, 0),
    ("context.rs", include_str!("../src/context.rs"), 0, 0),
    ("desktop.rs", include_str!("../src/desktop.rs"), 51, 51),
    (
        "desktop_state.rs",
        include_str!("../src/desktop_state.rs"),
        0,
        0,
    ),
    ("elements.rs", include_str!("../src/elements.rs"), 0, 0),
    ("engine.rs", include_str!("../src/engine.rs"), 0, 0),
    ("grounding.rs", include_str!("../src/grounding.rs"), 0, 0),
    ("lib.rs", include_str!("../src/lib.rs"), 0, 0),
    ("main.rs", include_str!("../src/main.rs"), 11, 11),
    ("apps.rs", include_str!("../src/apps.rs"), 0, 0),
    ("otak.rs", include_str!("../src/otak.rs"), 0, 0),
    ("mandor.rs", include_str!("../src/mandor.rs"), 0, 0),
    ("memory.rs", include_str!("../src/memory.rs"), 0, 0),
    ("observe.rs", include_str!("../src/observe.rs"), 0, 0),
    (
        "push_to_talk.rs",
        include_str!("../src/push_to_talk.rs"),
        0,
        0,
    ),
    ("routing.rs", include_str!("../src/routing.rs"), 0, 0),
    ("receipt.rs", include_str!("../src/receipt.rs"), 0, 0),
    ("sandbox.rs", include_str!("../src/sandbox.rs"), 10, 10),
    ("server.rs", include_str!("../src/server.rs"), 0, 0),
    ("sha256.rs", include_str!("../src/sha256.rs"), 1, 1),
    ("tray.rs", include_str!("../src/tray.rs"), 0, 0),
    ("uia.rs", include_str!("../src/uia.rs"), 44, 44),
    ("verify.rs", include_str!("../src/verify.rs"), 0, 0),
    ("voice.rs", include_str!("../src/voice.rs"), 0, 0),
    ("voiceprint.rs", include_str!("../src/voiceprint.rs"), 0, 0),
    ("bestn.rs", include_str!("../src/bestn.rs"), 0, 0),
    ("cropzoom.rs", include_str!("../src/cropzoom.rs"), 0, 0),
    ("dag.rs", include_str!("../src/dag.rs"), 0, 0),
    (
        "ground_router.rs",
        include_str!("../src/ground_router.rs"),
        0,
        0,
    ),
    ("interrupt.rs", include_str!("../src/interrupt.rs"), 0, 0),
    ("learn.rs", include_str!("../src/learn.rs"), 0, 0),
    ("mcp.rs", include_str!("../src/mcp.rs"), 0, 0),
    ("proactive.rs", include_str!("../src/proactive.rs"), 0, 0),
    ("semantic.rs", include_str!("../src/semantic.rs"), 0, 0),
    ("wake.rs", include_str!("../src/wake.rs"), 0, 0),
    ("fase4.rs", include_str!("../src/fase4.rs"), 0, 0),
];

#[test]
fn inventaris_unsafe_per_berkas_tetap() {
    let mut total_blocks = 0;
    let mut total_allows = 0;
    for (name, source, blocks, allows) in INVENTORY {
        assert_eq!(
            source.matches("unsafe {").count(),
            *blocks,
            "{name}: jumlah blok unsafe berubah; perbarui inventaris \
             ini dan SECURITY.md dengan sadar, bukan diam-diam"
        );
        assert_eq!(
            source.matches("#[allow(unsafe_code)]").count(),
            *allows,
            "{name}: jumlah allow(unsafe_code) berubah"
        );
        // Tiap blok berkomentar SAFETY yang menjelaskan alasannya.
        assert_eq!(
            source.matches("// SAFETY:").count(),
            *blocks,
            "{name}: tiap blok unsafe wajib berkomentar SAFETY"
        );
        // Tidak ada bentuk unsafe lain yang menyelinap.
        for form in ["unsafe fn", "unsafe impl", "unsafe trait"] {
            assert!(!source.contains(form), "{name}: {form} tidak diizinkan");
        }
        total_blocks += blocks;
        total_allows += allows;
    }
    assert_eq!(total_blocks, 117);
    assert_eq!(total_allows, 117);
}

#[test]
fn izin_unsafe_per_statement_bukan_per_fungsi() {
    for (name, source, _, _) in INVENTORY {
        let lines: Vec<&str> = source.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !line.contains("#[allow(unsafe_code)]") {
                continue;
            }
            // Baris kode berikutnya sesudah izin wajib statement
            // yang memuat bloknya, bukan deklarasi fungsi/impl.
            let next = lines[index + 1..]
                .iter()
                .map(|line| line.trim())
                .find(|line| !line.is_empty() && !line.starts_with("//"))
                .unwrap_or("");
            assert!(
                !next.starts_with("fn ")
                    && !next.starts_with("pub fn ")
                    && !next.starts_with("impl ")
                    && !next.starts_with("pub(crate) fn "),
                "{name}: allow(unsafe_code) level-fungsi di baris {}: {next}",
                index + 1
            );
        }
    }
}

#[test]
fn deny_unsafe_berlaku_di_luar_berkas_ffi() {
    let lib = include_str!("../src/lib.rs");
    assert!(lib.contains("#![deny(unsafe_code)]"));
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains("unsafe_code = \"deny\""));
    // SECURITY.md menyatakan inventaris yang sama secara terbuka.
    let security = include_str!("../SECURITY.md");
    for claim in [
        "`src/desktop.rs` | 51",
        "`src/sandbox.rs` | 10",
        "`src/sha256.rs` | 1",
        "`src/main.rs` | 11",
        "`src/uia.rs` | 44",
        "117 blok",
    ] {
        assert!(security.contains(claim), "SECURITY.md menyebut {claim}");
    }
}
