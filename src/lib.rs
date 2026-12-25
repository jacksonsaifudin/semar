#![deny(unsafe_code)]

//! SEMAR — inti asisten kontrol komputer yang aman.
//!
//! Prinsipnya sederhana: izin hanya untuk aksi berisiko. Hal sepele
//! (status, daftar file, baca di sandbox, notifikasi, buka/fokus
//! aplikasi daftar izin, gerak kursor, gulir, volume, pengaturan,
//! berhenti, daftar jendela/elemen, jendela aktif, keadaan volume)
//! langsung jalan tanpa izin. Aksi berisiko (tulis berkas, buka URL
//! publik, reset, ketik, tekan tombol, klik, tutup aplikasi,
//! mengaktifkan tombol, mengetik di kolom, tangkap layar) wajib
//! persetujuan eksplisit sekali pakai yang mengikat identitas elemen
//! persis, lalu hasilnya diverifikasi dari keadaan yang dibaca ulang.
//! Shell bebas, hapus, kata sandi, uang, nama elemen berbahaya, dan
//! URL lokal/privat selalu ditolak.
//!
//! Suara: Bos memberi perintah suara di HUD (Web Speech API id-ID),
//! SEMAR menjawab bersuara. Suara Bos adalah persetujuan mutlak,
//! kecuali reset: aksi berisiko yang diucapkan langsung jalan,
//! kata "setujui" menyetujui aksi yang menunggu, tetapi reset
//! tidak pernah lewat suara. Berhenti selalu lolos. Kategori
//! BLOCK tetap ditolak.
//!
//! Mandor: tujuan bahasa bebas Bos diteruskan ke bridge
//! Mandor lokal di loopback, yang mengembalikan rencana langkah
//! perintah SEMAR. Seluruh rencana divalidasi ulang lokal; langkah
//! berisiko berhenti menunggu persetujuan Bos, AI tidak pernah bisa
//! menyetujui langkahnya sendiri.

pub mod approval;
pub mod command;
pub mod context;
pub mod desktop;
pub mod desktop_state;
pub mod engine;
pub mod mandor;
pub mod observe;
pub mod push_to_talk;
pub mod receipt;
pub mod sandbox;
pub mod server;
pub mod sha256;
pub mod tray;
pub mod verify;
pub mod voice;
pub mod voiceprint;
pub mod wake;
