# Catatan perubahan

## 0.5.1 — 25 Desember 2026

Rilis perbaikan keamanan dan ketepatan sesudah audit eksternal
atas v0.5.0; tidak ada fitur baru dan tidak ada aturan izin yang
dilonggarkan.

- Klik berkoordinat yang gagal di tengah jalan (berhenti darurat
  atau alat bantu gagal sesudah klik pertama) kini memulihkan
  posisi kursor lama, sama seperti klik yang ditolak penjaga;
  pemulihan yang ikut gagal disebut di pesan galatnya.
- Pemeriksaan pty keturunan proses jendela kini gagal tertutup
  untuk proses se-pengguna yang daftar fd-nya disembunyikan
  (termasuk anak setgid), bukan hanya pemilik jendela; proses
  pengguna lain tetap tidak dicurigai hanya karena fd-nya
  tertutup bagi SEMAR.
- Pesan galat berkas token di Windows kini membedakan berkas
  hardlink yang ditolak dari kegagalan memeriksa berkasnya;
  keduanya tetap menolak.
- Penjaga klik kini menilai jendela di bawah penunjuk, bukan
  jendela berfokus: klik tanpa koordinat melewati pemeriksaan
  pointer sebelum jalan, dan klik berkoordinat menyimpan posisi
  kursor lalu memulihkannya bila pemeriksaan di tujuan menolak
  atau pemindahan gagal.
  Anak jendela di bawah kursor gagal tertutup bila alatnya gagal
  dibaca; anak ber-WM_CLASS melewati pemeriksaan penuh dan anak
  toolkit tanpa kelas wajib judul serta pid terbaca tidak
  memegang pty.
- Berkas token di Windows dibuka tanpa mengikuti reparse point
  dan hardlink-nya ditolak pada handle yang terbuka; syarat izin
  0600 dinyatakan sebagai syarat Unix, sedangkan ACL Windows
  adalah tanggung jawab pemilik.
- `shift+esc` (pengelola tugas browser) kini selalu ditolak;
  `esc`, pindah tab, dan `alt+d` tetap berisiko biasa.
- Inventaris unsafe dinyatakan terbuka di SECURITY.md: 40 blok
  FFI sistem operasi terisolasi di tiga berkas, masing-masing
  berizin per-statement dan berkomentar SAFETY, disematkan tes
  statis; `deny(unsafe_code)` berlaku di tempat lain.
- Gerbang serial mesin kini dipegang melintasi seluruh urutan
  persetujuan langkah rencana (intip persetujuan, observasi
  sebelum, eksekusi, observasi sesudah, receipt/undo/konteks)
  dan melintasi observasi sebelum/sesudah tiap langkah loop
  rencana, jadi perintah lain tidak bisa menyela di celahnya.
  Berhenti darurat tetap memotong tanpa antre gerbang.
- Sidik suara diperiksa ulang secara otoritatif sesudah gerbang
  serial didapat, sebelum persetujuan/eksekusi: profil yang
  diganti/dihapus atau kunci yang terpasang selama perintah
  suara antre kini menolak perintah itu, dengan penolakan yang
  sama persis. Pra-cek di luar gerbang dan pengecualian berhenti
  darurat tetap seperti sebelumnya.
- Alamat bridge Mandor dipersempit ke tepat `127.0.0.1` dengan
  port bebas (bukan 0); loopback lain seperti `::1` dan
  `127.0.0.2` kini ditolak dengan pesan yang menyebut alamat
  yang benar.
- Kunci cooldown transkrip suara kini dari bentuk perintah
  ternormalisasi yang dilipat huruf kecil Unicode, jadi varian
  panggilan/kapital/tanda baca akhir dari ucapan yang sama
  ter-dobel dan perintah berbeda tidak saling menekan.
  Transkrip yang gagal normalisasi hanya ter-dobel bila persis
  sama.
- Penolakan suara tanpa ciri tetap tidak mengunci sidik suara,
  dan kini dihitung penghitung audit terpisah yang
  di-rate-limit (audit pertama langsung, berikutnya tiap 100
  terkumpul atau sesudah 60 detik) tanpa mengubah respons.

## 0.5.0 — 25 Desember 2026

Rilis pertama SEMAR.

- Loop observasi rencana Mandor: satu langkah sekali jalan,
  keadaan dibaca sebelum/sesudah, hasil diverifikasi terhadap
  invariant langkah itu. Langkah gagal/tidak terverifikasi
  menghentikan sisa rencana apa adanya; retry hanya aksi sepele
  yang aman diulang (fokus/pengaturan/status/status volume, maks
  dua kali, target tidak berubah). Sesudah membaca konten tak
  tepercaya, langkah berikutnya wajib izin Bos, termasuk sesudah
  persetujuan di HUD — taint dan anggaran terbawa melewati
  persetujuan, bukan reset. Target elemen diikat identitasnya
  sebelum izin dan diperiksa ulang sebelum jalan.
- Receipt tiap langkah (id, aksi, target tersaring, vonis
  verifikasi, kelas reversibel) tanpa isi mentah/rahasia, panel
  status loop + receipt terakhir di HUD, dan konteks follow-up
  berkedaluwarsa: `ulangi`, `batalkan` (hanya volume/fokus yang
  reversibel; menimpa keadaan lebih baru wajib izin), `yang tadi`
  (ambigu/basi = klarifikasi, bukan tebakan).
- Kunci penghubung Mandor: bentuk `semar_mandor_` + 64
  heksadesimal acak, satu per mesin, berkas 0600 menang atas
  lingkungan, perbandingan waktu tetap, kunci lemah/kamus/pola
  ditolak, rotasi kunci berikutnya dan pencabutan lewat
  konfigurasi bridge, gagal tertutup sesudah autentikasi ditolak.
  Token lama acak kuat masih diterima demi kompatibilitas.
  Protokol membawa `id_tugas`, sisa anggaran yang tidak bisa
  dinaikkan bridge, versi eksplisit, dan ringkasan kegagalan
  berkosakata tertutup yang bukan permintaan rencana baru.
- Laporan kegagalan rencana belum dikirim otomatis ke bridge,
  dan belum ada tombol buka ulang sesudah autentikasi bridge
  ditolak selain memulai ulang proses.
- Penjaga desktop makin fail-closed: penerima ketik/tekan/klik yang
  tidak terbukti aman ditolak — termasuk judul jendela yang gagal
  dibaca, `_NET_WM_PID` yang tidak terbaca, dan sesi Wayland —
  dan nama elemen berbahaya ditolak sebelum persetujuan diminta.
  Di Windows `AppData\Local\Programs`/`WindowsApps` hanya
  dipercaya di dalam profil pengguna saat ini.
- Kunci satu instans per sandbox (direktori kunci; di Windows/macOS
  hapus manual sesudah crash bila yakin tidak ada instans berjalan)
  dan pembacaan berkas token diperketat: wajib berkas biasa
  berizin 0600, bukan symlink/hardlink/FIFO, maksimum 4096 byte.
  `--token` di baris perintah dihapus dan ditolak; pakai
  `--token-file` atau `SEMAR_TOKEN`.
- Sidik suara: jendela ciri dan kesegarannya dipersempit supaya
  suara lama tidak menempel ke perintah berikutnya.
- Panggilan "Semar" dan jawaban bersuara: callback ucapan lama
  tidak lagi membuka mikrofon saat SEMAR masih bicara, jadi gema
  suaranya sendiri tidak bisa jadi perintah atau persetujuan.
- Jalan lain ke DevTools Firefox (`shift+f5/f7/f9`,
  `ctrl+shift+e/m/z`) ditolak; redo tetap bisa lewat `ctrl+y`
  dengan persetujuan.
- Mikrofon sesi biasa berhenti sendiri sesudah 30 detik, dan
  ketukan tahan-untuk-bicara di bawah 50 ms dibuang utuh.
- Bridge Mandor: koneksi belum-autentikasi tidak bisa menahan
  semua slot; yang tertua dikorbankan untuk SEMAR yang sah.
- Berhenti darurat tidak lagi mengantre di belakang banjir
  koneksi: jalur penuh server ditangani paralel berkuota, jadi
  `POST /stop` sah langsung dilayani walau kuota koneksi habis.
- Asisten kontrol komputer lokal dalam satu binary Rust tanpa
  dependensi: keyboard, mouse, aplikasi daftar izin, pengaturan,
  dan berkas di dalam satu folder sandbox.
- Izin hanya untuk aksi berisiko. Hal sepele langsung jalan; aksi
  yang mengubah sesuatu menunggu persetujuan eksplisit sekali pakai
  atas aksi persisnya; shell bebas, hapus, kata sandi, uang, dan
  URL lokal/privat selalu ditolak.
- Perintah suara Bahasa Indonesia di HUD browser (Chrome/Edge),
  panggilan "Semar", tombol tahan-untuk-bicara, jawaban bersuara,
  dan sidik suara pemilik sebagai penyaring kemiripan.
- Membaca keadaan desktop: daftar jendela, jendela aktif, dan
  status volume di Linux/X11; tangkap layar ke sandbox; hasil aksi
  diverifikasi sesudah dijalankan. Mengaktifkan tombol dan mengisi
  kolom berdasarkan peran + nama logikanya lengkap dan teruji,
  tetapi jembatan aksesibilitas platformnya belum terpasang, jadi
  perintah elemen saat ini gagal dengan pesan jelas.
- Otak multi-langkah lewat bridge lokal: tujuan bahasa bebas
  disusun jadi rencana, pratinjau persis ditampilkan dulu, dan
  tiap langkah berisiko tetap menunggu persetujuan pemilik.
  SEMAR sendiri tidak memegang kunci API dan tidak bicara ke
  internet; bridge lokal yang memegangnya.
- `semar --version` untuk melaporkan versi binary.
- Pengerasan bridge Mandor: autentikasi dua arah terikat endpoint
  persis, deadline total anti slow-drip, token acak wajib, dan
  filter URL lokal/rahasia rencana AI diperketat.
- Pengerasan server HUD: kuota koneksi keras tanpa memutus koneksi
  sah, jalur darurat berhenti tetap masuk saat penuh, rencana lama
  gugur sesudah stop/reset, dan sidik suara dibekukan selama
  berhenti darurat.
- Aplikasi daftar izin di-pin identitas + hash isinya saat start;
  tempel clipboard, DevTools, menu konteks, dan pindah jendela
  ditolak seperti klik tengah; URL yang resolusi DNS-nya gagal
  ditolak (fail-closed).

Catatan jujur rilis ini:

- Binary Linux butuh glibc 2.39+ (Ubuntu 24.04+); distro lebih
  lama bangun dari sumber.
- Binary Windows adalah pratinjau hasil cross-compile dan belum
  pernah dijalankan di Windows asli.
- Linux butuh program bantu eksternal untuk sebagian aksi desktop
  (`xdotool`, `xprop`, `xwininfo`, `wmctrl`, `pactl`); Wayland
  belum didukung jalur desktopnya, dan elemen aksesibilitas Linux
  belum punya jembatan.
- Keyboard macOS ditolak sampai pemeriksa jendela fokusnya ada.
- Sidik suara adalah penyaring kemiripan, bukan autentikasi:
  rekaman suara pemilik masih bisa lolos.
