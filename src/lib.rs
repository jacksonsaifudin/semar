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
//! PowerShell/CMD/terminal/coding adalah aksi berisiko berizin
//! perintah persis (keputusan pemilik), bukan BLOCK; yang tetap
//! ditolak: hapus, kata sandi, uang, nama elemen berbahaya, URL
//! lokal/privat, corpus shell berbahaya, dan berkas operasional
//! Windows.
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
//! menyetujui langkahnya sendiri. Langkah non-destruktif yang gagal
//! verifikasi sesudah retry deterministik bisa meminta patch replan
//! terbatas amplop kapabilitas rencana asli (maks 2 kali, semua
//! langkah patch wajib izin baru); patch di luar amplop ditolak
//! seluruhnya.
//!
//! Memori berlapis lokal (sesi RAM, preferensi, fakta persisten
//! sandbox) hanya ditulis perintah pemilik langsung; konflik tidak
//! ditimpa diam-diam, rahasia diredaksi sebelum simpan, audit
//! hanya hash kunci, dan isi memori tidak pernah masuk payload
//! bridge atau memberi izin apa pun.
//!
//! Routing hemat token memilih jalur termurah yang cukup
//! (lokal, klarifikasi, model kecil, model kuat) tanpa mengubah
//! izin apa pun; konteks bridge dipadatkan dan anggaran token
//! estimasi per tugas direservasi sebelum panggilan. Mode
//! privasi lokal adalah saklar pemilik yang menutup seluruh
//! egress bridge sambil membiarkan perintah lokal tetap jalan.

pub mod alias;
pub mod approval;
pub mod catalog;
pub mod command;
pub mod context;
pub mod desktop;
pub mod desktop_state;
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
pub mod verify;
pub mod voice;
pub mod voiceprint;
pub mod wake;
