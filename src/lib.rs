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
//! hanya label audit. Yang tidak dikenal/ambigu tetap
//! klarifikasi jujur, bukan tebakan; yang tidak bisa dieksekusi
//! teknis (mis. uang tanpa kanal pembayaran terhubung) gagal
//! jujur. Semua aksi tercatat di audit log dan tombol Berhenti
//! Darurat tetap menghentikan aksi baru sampai reset.
//!
//! Siapa pun yang memegang token HUD, atau suara siapa pun yang
//! terdengar, bisa memerintah apa pun. Jangan bagikan token HUD.
//!
//! Mandor: tujuan bahasa bebas diteruskan ke bridge Mandor lokal
//! di loopback, yang mengembalikan rencana langkah perintah
//! SEMAR. Rencana divalidasi bentuknya secara lokal lalu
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
pub mod atspi;
pub mod catalog;
pub mod command;
pub mod context;
pub mod desktop;
pub mod desktop_state;
pub mod elements;
pub mod engine;
pub mod grounding;
pub mod mandor;
pub mod memory;
pub mod observe;
pub mod push_to_talk;
pub mod receipt;
pub mod routing;
pub mod sandbox;
pub mod server;
pub mod sha256;
pub mod tray;
pub mod uia;
pub mod verify;
pub mod voice;
pub mod voiceprint;
pub mod wake;
