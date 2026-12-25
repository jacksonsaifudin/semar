# Keamanan

SEMAR mengendalikan keyboard, mouse, dan aplikasi di komputer
pemiliknya, jadi laporan celah keamanan sangat dihargai.

Cara melapor:

- Buka issue di repositori ini untuk celah yang tidak sensitif.
- Untuk celah yang bisa dipakai menyerang pengguna lain, jangan
  sertakan langkah eksploitasi lengkap di issue publik; cukup
  sebutkan area yang terdampak dan versi SEMAR (`semar --version`),
  lalu rincian dibahas dari sana.

Yang sudah diketahui dan dinyatakan terbuka di README (bagian
"Residu dan batas jujur") bukan temuan baru, tetapi laporan yang
memperluas atau membuktikan dampaknya tetap diterima.

Versi yang didukung: rilis terbaru saja.

## Model ancaman singkat

SEMAR mengendalikan keyboard, mouse, dan aplikasi pemiliknya.
Gerbang utamanya: aksi sepele langsung jalan; aksi berisiko dari
teks wajib persetujuan sekali pakai terikat aksi persis; suara
pemilik adalah persetujuan mutlak (keputusan desain, dinyatakan
terbuka); shell bebas, hapus, kata sandi, uang, dan URL lokal
selalu ditolak; rencana AI melewati gerbang yang sama dan tidak
bisa menyetujui langkahnya sendiri. Rencana dijalankan sebagai
loop observasi: langkah gagal/tidak terverifikasi menghentikan
sisa rencana, retry hanya aksi sepele yang aman diulang, dan
sesudah membaca konten tak tepercaya langkah berikutnya wajib
izin pemilik (taint terbawa melewati persetujuan HUD). Receipt
langkah menyaring rahasia dan tidak memuat isi mentah; undo hanya
volume/fokus, menimpa keadaan lebih baru wajib izin. Kunci
penghubung bridge satu per mesin (berkas token menang atas
lingkungan, waktu tetap, kunci lemah ditolak, rotasi/pencabutan
lewat konfigurasi bridge, gagal tertutup sesudah autentikasi
ditolak); ringkasan kegagalan ke bridge berkosakata tertutup dan
bukan jalur rencana baru.

Penjaga injeksi keyboard/pointer gagal tertutup: penerima yang
tidak terbukti aman (judul gagal dibaca, `_NET_WM_PID` tidak
terbaca, WM_CLASS tidak terbaca, sesi Wayland, lokasi citra
Windows di luar lokasi pemasangan tepercaya — `AppData\Local\
Programs`/`WindowsApps` hanya di profil pengguna saat ini)
ditolak. Klik dinilai dari jendela di bawah penunjuk, bukan
jendela berfokus; anak jendela di bawah kursor yang alatnya gagal
dibaca menolak klik (hanya properti WM_CLASS yang memang absen
yang bukan kegagalan), anak ber-WM_CLASS melewati pemeriksaan
penuh yang sama, dan klik berkoordinat yang ditolak pemeriksa
memulihkan posisi kursor lama, begitu juga pemindahan yang
  gagal. Berkas token wajib berkas biasa,
bukan symlink/hardlink/FIFO: di Unix berizin 0600, di Windows
dibuka tanpa mengikuti reparse point dan hardlink-nya ditolak
pada handle yang terbuka, sedangkan ACL berkas adalah tanggung
jawab pemilik (SEMAR tidak memeriksa atau mengatur ACL Windows);
token lewat `--token` di baris perintah ditolak. Kunci satu instans adalah direktori di dalam sandbox;
di Windows/macOS sesudah crash folder kunci itu dihapus manual
bila yakin tidak ada instans berjalan. DevTools/konsol dan
`shift+esc` (pengelola tugas browser) diblokir sebagai combo
tombol; `ctrl+y` (redo), `esc`, pindah tab, dan `alt+d` tetap
berisiko dan wajib persetujuan. Modul wake/tahan-untuk-bicara Rust adalah mesin
acuan yang belum terhubung ke runtime (HUD browser yang dipakai).
Residu TOCTOU jalur path Windows dinyatakan di README.

Di luar batas perlindungan: proses lain setingkat user/admin yang
sama (bisa membaca memori/berkas, menyadap loopback, atau
meneruskan handshake bridge), rekaman/kloning suara di ruangan
yang sama (sidik suara adalah penyaring kemiripan, bukan
autentikasi), redirect browser sesudah URL dibuka, dan jendela
yang mencuri fokus sesudah persetujuan ketik/klik. Rincian dan
residu per platform ada di README bagian "Residu dan batas jujur"
dan "Catatan keamanan".

Melapor celah sensitif: pakai fitur laporan kerentanan privat
GitHub pada repositori ini bila tersedia; bila tidak, buka issue
tanpa langkah eksploitasi dan sebutkan area + versi saja.

## Inventaris unsafe

`deny(unsafe_code)` berlaku untuk seluruh crate (atribut di
`src/lib.rs` dan lints di `Cargo.toml`). Pengecualiannya hanya
FFI sistem operasi yang terisolasi di tiga berkas, total 40 blok,
masing-masing berizin per-statement dan berkomentar SAFETY;
jumlahnya disematkan tes statis supaya tidak berubah diam-diam.

| Berkas | Blok | Isi |
| --- | ---: | --- |
| `src/desktop.rs` | 30 | FFI Windows user32/kernel32/advapi32: SendInput, jendela foreground/di bawah kursor, proses dan integritasnya |
| `src/sandbox.rs` | 9 | FFI Unix `open`/`openat`/`close` per komponen path sandbox dan FFI Windows informasi berkas/path akhir dari handle |
| `src/sha256.rs` | 1 | FFI Windows `BCryptGenRandom` untuk byte acak sistem |

Di luar tiga berkas itu tidak ada blok unsafe sama sekali.
