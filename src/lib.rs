#![deny(unsafe_code)]

//! SEMAR — asisten kontrol komputer lokal tanpa izin.
//!
//! Keputusan pemilik: TIDAK PERLU IZIN APA PUN. Semua aksi yang
//! persis langsung dijalankan dari jalur mana pun — suara yang
//! terdengar, ketik panel/CLI, dan rencana bridge/AI — termasuk
//! hapus, shell, kata sandi/OTP, uang, URL lokal/privat, berkas
//! operasional Windows, reset, mode privasi mati, dan memori.
//! Tidak ada persetujuan menunggu, klik setuju, hash persetujuan,
//! atau kedaluwarsa persetujuan. Klasifikasi sepele/berisiko
//! hanya label audit. SEMAR tidak pernah menolak permintaan
//! pemilik: Bahasa Indonesia bebas ditafsirkan otak lokal SEMAR
//! sendiri tanpa API/kunci/jaringan; yang belum bisa lokal
//! diteruskan ke guru kepintaran opsional dan rencananya langsung
//! dijalankan, lalu hasil guru yang berhasil dipelajari otak
//! lokal. Tanpa guru, SEMAR menjawab jujur dari otak lokal. Yang tidak
//! bisa dieksekusi teknis (mis. uang tanpa kanal pembayaran
//! terhubung) gagal jujur. Semua aksi tercatat di audit log dan tombol Berhenti
//! Darurat tetap menghentikan aksi baru sampai reset.
//!
//! Siapa pun yang memegang token HUD, atau suara siapa pun yang
//! terdengar, bisa memerintah apa pun. Jangan bagikan token HUD.
//!
//! Otak lokal menafsirkan tujuan bahasa bebas menjadi rencana
//! langkah perintah SEMAR; guru kepintaran opsional (penyedia AI
//! pilihan pemilik atau bridge lama loopback) hanya dipanggil
//! bila otak lokal buntu. Rencana divalidasi bentuknya secara lokal lalu
//! langkahnya langsung dijalankan dan diverifikasi dari keadaan
//! yang dibaca ulang. Langkah non-destruktif yang gagal
//! verifikasi sesudah retry deterministik bisa meminta patch
//! replan terbatas amplop rencana asli (maks 2 kali); patch itu
//! pun langsung dijalankan tanpa izin baru.
//!
//! Memori berlapis lokal (sesi RAM, preferensi, fakta persisten
//! sandbox): konflik tidak ditimpa diam-diam, rahasia diredaksi
//! sebelum simpan, audit hanya hash kunci, dan isi memori tidak
//! pernah masuk payload bridge.
//!
//! Routing hemat token memilih jalur termurah yang cukup
//! (lokal, klarifikasi, model kecil, model kuat); konteks bridge
//! dipadatkan dan anggaran token estimasi per tugas direservasi
//! sebelum panggilan. Mode privasi lokal adalah saklar yang
//! menutup egress bridge sambil membiarkan perintah lokal jalan;
//! mematikannya pun langsung tanpa izin.

pub mod alias;
pub mod apps;
pub mod atspi;
pub mod avatar_data;
pub mod bahasa;
pub mod bench_harness;
pub mod bestn;
pub mod catalog;
pub mod cdp;
pub mod command;
pub mod context;
pub mod cropzoom;
pub mod daemon;
pub mod dag;
pub mod desktop;
pub mod desktop_state;
pub mod distilasi;
pub mod dxgi;
pub mod elements;
pub mod engine;
pub mod fase4;
pub mod ground_router;
pub mod grounding;
pub mod hitung;
pub mod interrupt;
pub mod kapabilitas;
pub mod klasifikasi;
pub mod konsolidasi;
pub mod layar;
pub mod learn;
pub mod mandor;
pub mod mcp;
pub mod mcp_transport;
pub mod memory;
pub mod memory_temporal;
pub mod observe;
pub mod otak;
pub mod otak_lokal;
pub mod pencarian;
pub mod pengetahuan;
pub mod perencana;
pub mod persist;
pub mod pilar;
pub mod pilot;
pub mod pilot_runtime;
pub mod pola;
pub mod proactive;
pub mod push_to_talk;
pub mod receipt;
pub mod router_pro;
pub mod routing;
pub mod sandbox;
pub mod semantic;
pub mod sembuh;
pub mod server;
pub mod sha256;
pub mod sidecar;
pub mod transaksi;
pub mod tray;
pub mod uia;
pub mod verify;
pub mod visual;
pub mod visual2;
pub mod voice;
pub mod voice_gate;
pub mod voice_offline;
pub mod voiceprint;
pub mod wake;
pub mod wave;
pub mod win_native;
pub mod win_security;
pub mod win_tray;

// Modul paket upgrade v0.9.8 (perpustakaan; wiring jalur utama hanya yang aman,
// tidak ada gerbang baru yang menolak pemilik — lihat CHANGELOG).
pub mod auto_updater;
pub mod fase2_pipeline;
pub mod hw_autodetect;
pub mod local_swarm;
pub mod proactive_autopilot;
pub mod self_debug_loop;
pub mod shadow_desktop;
pub mod skill_distill;
pub mod sse_hub;
pub mod termux_bridge;
pub mod tray_hotkey_win;
pub mod v098_wiring;
pub mod vram_orchestrator;
pub mod wake_word;
pub mod wayang_overlay;
pub mod whisper_sidecar;
pub mod workflow_compiler;

// Modul subsistem v0.9.9 (suara, vision, memori, rutinitas; wiring
// HUD di v099_wiring, tanpa gerbang baru yang menolak pemilik).
pub mod context_compressor;
pub mod native_mic_win;
pub mod pilot_vision_gate;
pub mod screen_diff;
pub mod skill_memory_engine;
pub mod teach_routines;
pub mod uia_tree_win;
pub mod v099_wiring;
pub mod voice_id_local;
pub mod voice_output_boost;
pub mod voice_pipeline_v099;
