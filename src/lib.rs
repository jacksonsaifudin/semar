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
//! SEMAR menjawab bersuara. Suara Bos adalah persetujuan mutlak:
//! aksi berisiko yang diucapkan langsung jalan, kata "setujui"
//! menyetujui aksi yang menunggu. Kategori BLOCK tetap ditolak.

pub mod approval;
pub mod command;
pub mod desktop;
pub mod desktop_state;
pub mod engine;
pub mod push_to_talk;
pub mod sandbox;
pub mod server;
pub mod sha256;
pub mod tray;
pub mod verify;
pub mod voice;
pub mod voiceprint;
pub mod wake;
