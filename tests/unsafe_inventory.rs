//! Inventaris unsafe yang disematkan: jumlah blok dan izin per
//! berkas tidak boleh berubah diam-diam. Unsafe hanya untuk FFI
//! sistem operasi di dua puluh satu berkas, tiap blok langsung jalan
//! per-statement dan berkomentar SAFETY; di tempat lain
//! `deny(unsafe_code)` berlaku (lib.rs dan lints Cargo).
//! Semua berkas `src/*.rs` terdaftar di sini, termasuk yang
//! nol, supaya berkas baru tidak bisa membawa unsafe tanpa
//! terdaftar. Angka yang sama dinyatakan terbuka di
//! SECURITY.md.

/// (nama berkas, isi, jumlah blok unsafe, jumlah izin)
const INVENTORY: &[(&str, &str, usize, usize)] = &[
    ("alias.rs", include_str!("../src/alias.rs"), 0, 0),
    ("apps.rs", include_str!("../src/apps.rs"), 0, 0),
    ("atspi.rs", include_str!("../src/atspi.rs"), 0, 0),
    (
        "avatar_data.rs",
        include_str!("../src/avatar_data.rs"),
        0,
        0,
    ),
    ("bahasa.rs", include_str!("../src/bahasa.rs"), 0, 0),
    (
        "bench_harness.rs",
        include_str!("../src/bench_harness.rs"),
        0,
        0,
    ),
    ("bestn.rs", include_str!("../src/bestn.rs"), 0, 0),
    ("catalog.rs", include_str!("../src/catalog.rs"), 0, 0),
    ("cdp.rs", include_str!("../src/cdp.rs"), 0, 0),
    ("command.rs", include_str!("../src/command.rs"), 0, 0),
    ("context.rs", include_str!("../src/context.rs"), 0, 0),
    ("cropzoom.rs", include_str!("../src/cropzoom.rs"), 0, 0),
    ("daemon.rs", include_str!("../src/daemon.rs"), 46, 46),
    ("dag.rs", include_str!("../src/dag.rs"), 0, 0),
    ("desktop.rs", include_str!("../src/desktop.rs"), 74, 74),
    (
        "desktop_state.rs",
        include_str!("../src/desktop_state.rs"),
        0,
        0,
    ),
    ("distilasi.rs", include_str!("../src/distilasi.rs"), 0, 0),
    ("elements.rs", include_str!("../src/elements.rs"), 0, 0),
    ("engine.rs", include_str!("../src/engine.rs"), 0, 0),
    ("fase4.rs", include_str!("../src/fase4.rs"), 0, 0),
    (
        "ground_router.rs",
        include_str!("../src/ground_router.rs"),
        0,
        0,
    ),
    ("grounding.rs", include_str!("../src/grounding.rs"), 0, 0),
    ("hitung.rs", include_str!("../src/hitung.rs"), 0, 0),
    ("interrupt.rs", include_str!("../src/interrupt.rs"), 0, 0),
    (
        "kapabilitas.rs",
        include_str!("../src/kapabilitas.rs"),
        0,
        0,
    ),
    (
        "klasifikasi.rs",
        include_str!("../src/klasifikasi.rs"),
        0,
        0,
    ),
    (
        "konsolidasi.rs",
        include_str!("../src/konsolidasi.rs"),
        0,
        0,
    ),
    ("layar.rs", include_str!("../src/layar.rs"), 0, 0),
    ("learn.rs", include_str!("../src/learn.rs"), 0, 0),
    ("lib.rs", include_str!("../src/lib.rs"), 0, 0),
    ("main.rs", include_str!("../src/main.rs"), 14, 14),
    ("mandor.rs", include_str!("../src/mandor.rs"), 0, 0),
    ("mcp.rs", include_str!("../src/mcp.rs"), 0, 0),
    (
        "mcp_transport.rs",
        include_str!("../src/mcp_transport.rs"),
        1,
        1,
    ),
    ("memory.rs", include_str!("../src/memory.rs"), 0, 0),
    (
        "memory_temporal.rs",
        include_str!("../src/memory_temporal.rs"),
        0,
        0,
    ),
    ("observe.rs", include_str!("../src/observe.rs"), 0, 0),
    ("otak.rs", include_str!("../src/otak.rs"), 0, 0),
    ("otak_lokal.rs", include_str!("../src/otak_lokal.rs"), 0, 0),
    ("pencarian.rs", include_str!("../src/pencarian.rs"), 0, 0),
    (
        "pengetahuan.rs",
        include_str!("../src/pengetahuan.rs"),
        0,
        0,
    ),
    ("perencana.rs", include_str!("../src/perencana.rs"), 0, 0),
    ("persist.rs", include_str!("../src/persist.rs"), 0, 0),
    ("dxgi.rs", include_str!("../src/dxgi.rs"), 24, 24),
    ("pilar.rs", include_str!("../src/pilar.rs"), 0, 0),
    ("pilot.rs", include_str!("../src/pilot.rs"), 0, 0),
    (
        "pilot_runtime.rs",
        include_str!("../src/pilot_runtime.rs"),
        0,
        0,
    ),
    ("pola.rs", include_str!("../src/pola.rs"), 0, 0),
    ("proactive.rs", include_str!("../src/proactive.rs"), 0, 0),
    (
        "push_to_talk.rs",
        include_str!("../src/push_to_talk.rs"),
        0,
        0,
    ),
    ("receipt.rs", include_str!("../src/receipt.rs"), 0, 0),
    ("router_pro.rs", include_str!("../src/router_pro.rs"), 0, 0),
    ("routing.rs", include_str!("../src/routing.rs"), 0, 0),
    ("sandbox.rs", include_str!("../src/sandbox.rs"), 11, 11),
    ("semantic.rs", include_str!("../src/semantic.rs"), 0, 0),
    ("sembuh.rs", include_str!("../src/sembuh.rs"), 8, 8),
    ("server.rs", include_str!("../src/server.rs"), 0, 0),
    ("sha256.rs", include_str!("../src/sha256.rs"), 1, 1),
    ("sidecar.rs", include_str!("../src/sidecar.rs"), 0, 0),
    ("transaksi.rs", include_str!("../src/transaksi.rs"), 0, 0),
    ("tray.rs", include_str!("../src/tray.rs"), 0, 0),
    ("uia.rs", include_str!("../src/uia.rs"), 44, 44),
    ("verify.rs", include_str!("../src/verify.rs"), 0, 0),
    ("visual.rs", include_str!("../src/visual.rs"), 0, 0),
    ("visual2.rs", include_str!("../src/visual2.rs"), 11, 11),
    ("voice.rs", include_str!("../src/voice.rs"), 0, 0),
    (
        "voice_offline.rs",
        include_str!("../src/voice_offline.rs"),
        0,
        0,
    ),
    ("voice_gate.rs", include_str!("../src/voice_gate.rs"), 0, 0),
    ("voiceprint.rs", include_str!("../src/voiceprint.rs"), 0, 0),
    ("wake.rs", include_str!("../src/wake.rs"), 0, 0),
    ("wave.rs", include_str!("../src/wave.rs"), 0, 0),
    ("win_native.rs", include_str!("../src/win_native.rs"), 7, 7),
    (
        "win_security.rs",
        include_str!("../src/win_security.rs"),
        14,
        14,
    ),
    ("win_tray.rs", include_str!("../src/win_tray.rs"), 27, 27),
    (
        "auto_updater.rs",
        include_str!("../src/auto_updater.rs"),
        0,
        0,
    ),
    (
        "fase2_pipeline.rs",
        include_str!("../src/fase2_pipeline.rs"),
        0,
        0,
    ),
    (
        "hw_autodetect.rs",
        include_str!("../src/hw_autodetect.rs"),
        1,
        1,
    ),
    (
        "local_swarm.rs",
        include_str!("../src/local_swarm.rs"),
        0,
        0,
    ),
    (
        "proactive_autopilot.rs",
        include_str!("../src/proactive_autopilot.rs"),
        16,
        16,
    ),
    (
        "self_debug_loop.rs",
        include_str!("../src/self_debug_loop.rs"),
        0,
        0,
    ),
    (
        "shadow_desktop.rs",
        include_str!("../src/shadow_desktop.rs"),
        15,
        15,
    ),
    (
        "skill_distill.rs",
        include_str!("../src/skill_distill.rs"),
        0,
        0,
    ),
    ("sse_hub.rs", include_str!("../src/sse_hub.rs"), 0, 0),
    (
        "termux_bridge.rs",
        include_str!("../src/termux_bridge.rs"),
        0,
        0,
    ),
    (
        "tray_hotkey_win.rs",
        include_str!("../src/tray_hotkey_win.rs"),
        7,
        7,
    ),
    (
        "vram_orchestrator.rs",
        include_str!("../src/vram_orchestrator.rs"),
        0,
        0,
    ),
    ("wake_word.rs", include_str!("../src/wake_word.rs"), 0, 0),
    (
        "wayang_overlay.rs",
        include_str!("../src/wayang_overlay.rs"),
        21,
        21,
    ),
    (
        "whisper_sidecar.rs",
        include_str!("../src/whisper_sidecar.rs"),
        0,
        0,
    ),
    (
        "v098_wiring.rs",
        include_str!("../src/v098_wiring.rs"),
        0,
        0,
    ),
    (
        "workflow_compiler.rs",
        include_str!("../src/workflow_compiler.rs"),
        0,
        0,
    ),
    (
        "context_compressor.rs",
        include_str!("../src/context_compressor.rs"),
        0,
        0,
    ),
    (
        "native_mic_win.rs",
        include_str!("../src/native_mic_win.rs"),
        12,
        12,
    ),
    (
        "pilot_vision_gate.rs",
        include_str!("../src/pilot_vision_gate.rs"),
        0,
        0,
    ),
    (
        "screen_diff.rs",
        include_str!("../src/screen_diff.rs"),
        0,
        0,
    ),
    (
        "skill_memory_engine.rs",
        include_str!("../src/skill_memory_engine.rs"),
        0,
        0,
    ),
    (
        "teach_routines.rs",
        include_str!("../src/teach_routines.rs"),
        0,
        0,
    ),
    (
        "uia_tree_win.rs",
        include_str!("../src/uia_tree_win.rs"),
        8,
        8,
    ),
    (
        "v099_wiring.rs",
        include_str!("../src/v099_wiring.rs"),
        0,
        0,
    ),
    (
        "voice_id_local.rs",
        include_str!("../src/voice_id_local.rs"),
        0,
        0,
    ),
    (
        "voice_output_boost.rs",
        include_str!("../src/voice_output_boost.rs"),
        11,
        11,
    ),
    (
        "voice_pipeline_v099.rs",
        include_str!("../src/voice_pipeline_v099.rs"),
        0,
        0,
    ),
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
    assert_eq!(total_blocks, 373);
    assert_eq!(total_allows, 373);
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
        "`src/desktop.rs` | 74",
        "`src/sandbox.rs` | 11",
        "`src/sha256.rs` | 1",
        "`src/main.rs` | 14",
        "`src/uia.rs` | 44",
        "`src/sembuh.rs` | 8",
        "`src/daemon.rs` | 46",
        "`src/mcp_transport.rs` | 1",
        "`src/visual2.rs` | 11",
        "`src/dxgi.rs` | 24",
        "`src/win_native.rs` | 7",
        "`src/win_security.rs` | 14",
        "`src/win_tray.rs` | 27",
        "`src/hw_autodetect.rs` | 1",
        "`src/proactive_autopilot.rs` | 16",
        "`src/shadow_desktop.rs` | 15",
        "`src/tray_hotkey_win.rs` | 7",
        "`src/wayang_overlay.rs` | 21",
        "`src/native_mic_win.rs` | 12",
        "`src/uia_tree_win.rs` | 8",
        "`src/voice_output_boost.rs` | 11",
        "373 blok",
    ] {
        assert!(security.contains(claim), "SECURITY.md menyebut {claim}");
    }
}
