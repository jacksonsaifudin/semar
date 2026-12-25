# SEMAR

SEMAR adalah asisten kontrol komputer lokal yang dinamai dari tokoh
punakawan dalam wayang Jawa: penasihat yang tenang, yang menjaga
tuannya dari keputusan gegabah. Inti amannya ada di sini, beserta pembacaan keadaan desktopnya.

Prinsipnya satu: **izin hanya untuk aksi berisiko.** Hal sepele langsung
jalan tanpa izin, supaya memakai SEMAR tidak terasa seperti mengisi
formulir. Aksi yang mengubah sesuatu wajib disetujui secara eksplisit,
sekali pakai, sesudah aksi persisnya ditampilkan. Sisanya ditolak.

SEMAR bukan autopilot. Ia tidak menebak maksud, tidak menjalankan
perintah bebas, dan tidak mengambil keputusan sendiri.

## Unduh

Rilis tersedia di
[halaman rilis GitHub](https://github.com/jacksonsaifudin/semar/releases):
binary Linux x86_64 (`.tar.gz`) dan pratinjau Windows x86_64
(`.zip`, hasil cross-compile, belum teruji di Windows asli),
beserta `SHA256SUMS` untuk memeriksa unduhan tidak berubah:

Linux (butuh glibc 2.39 atau lebih baru, mis. Ubuntu 24.04+;
distro lebih lama bangun dari sumber):

```sh
sha256sum -c SHA256SUMS
./semar --version
./semar demo
./semar serve --sandbox ~/semar-sandbox \
  --allow-app firefox=/usr/bin/firefox \
  --allow-app chrome=/usr/bin/google-chrome
```

Windows (pratinjau): ekstrak `.zip`, lalu di PowerShell
`Get-FileHash .\semar.exe -Algorithm SHA256` untuk memeriksa hash
terhadap `SHA256SUMS`, kemudian `.\semar.exe --version` dan
`.\semar.exe serve --sandbox $HOME\semar-sandbox --allow-app chrome="C:\Program Files\Google\Chrome\Application\chrome.exe"`.

Di Linux, sebagian aksi desktop butuh program bantu eksternal:
`xdotool`, `xprop`, `xwininfo` (keyboard/mouse/klik), `wmctrl`
(tutup aplikasi), `pactl` (volume), dan ImageMagick (tangkap
layar). Tanpa program itu aksi terkait ditolak dengan pesan
jelas, bukan dijalankan setengah. Suara butuh Chrome atau Edge.

Membangun dari sumber: lihat "Cara pakai" di bawah. Catatan
perubahan ada di `CHANGELOG.md`, cara melapor celah di
`SECURITY.md`.

## Mandor (otak multi-langkah)

Bos memberi tujuan bahasa bebas, Mandor menyusun rencana langkah,
SEMAR yang menjaga gerbangnya:

1. Jalankan bridge Mandor lokal (bridge yang memegang API key AI,
   SEMAR tidak pernah memegangnya; satu-satunya sentuhan jaringan
   SEMAR sendiri adalah resolusi DNS untuk memeriksa tujuan URL
   tidak menunjuk alamat lokal):

   ```sh
   MANDOR_API_KEY=... MANDOR_MODEL=... MANDOR_TOKEN=<token-bersama> python3 examples/mandor-bridge.py
   ```

2. Pasang ke SEMAR:

   ```sh
   SEMAR_MANDOR_TOKEN=<token-bersama> semar serve --sandbox ~/semar-sandbox \
       --mandor-url http://127.0.0.1:8791/plan
   ```

   Atau sekali jalan dari terminal:
   `semar mandor --sandbox DIR --mandor-url http://127.0.0.1:8791/plan <tujuan...>`

3. Di HUD, tulis tujuan di kotak "Tujuan untuk Mandor", klik
   "Minta rencana Mandor". Belum ada yang dijalankan: Bos memeriksa
   langkah persisnya + klasifikasinya dulu, lalu klik "Jalankan
   rencana ini". Langkah sepele jalan; langkah berisiko berhenti
   satu-satu di kotak persetujuan yang sama, dan sisa rencana hanya
   lanjut sesudah Bos menyetujui langkah itu **dan** langkah itu
   terverifikasi dari keadaan yang dibaca ulang. Membatalkan satu
   langkah membatalkan seluruh sisa rencana.

Aturan kerasnya, ditegakkan SEMAR bukan prompt AI:

- Bridge hanya boleh di `127.0.0.1` persis dengan port bebas
  (bukan 0); loopback lain (`::1`, `127.0.0.2`, …), nama host,
  dan alamat luar ditolak. Kunci bersama **wajib**, satu
  per mesin, bentuknya `semar_mandor_` diikuti 64 digit heksadesimal
  acak (token lama acak kuat 32–256 karakter grafis ASCII masih
  diterima demi kompatibilitas; kunci pola berulang, berurutan,
  kata kamus, atau semua nol ditolak). Berkas kunci
  (`--mandor-token-file`; di Unix izin 0600, di Windows bukan
  symlink/hardlink dan ACL tanggung jawab pemilik) menang atas
  variabel lingkungan
  (`SEMAR_MANDOR_TOKEN`); nilainya sama dengan `MANDOR_TOKEN` di
  bridge dan tidak pernah tampil di layar, audit, atau laporan.
  Autentikasinya dua arah dan dibandingkan dengan waktu tetap:
  bridge membuktikan memegang kunci atas nonce acak dan endpoint
  persisnya sebelum tujuan dikirim, respons rencana terikat nonce
  itu anti-replay. Rotasi: pasang kunci baru sebagai kunci
  berikutnya di bridge (`MANDOR_TOKEN_NEXT` /
  `MANDOR_TOKEN_NEXT_FILE`) selama jendela pergantian, lalu jadikan
  kunci utama dan buang yang lama; pencabutan adalah mengganti
  konfigurasi bridge. Bila autentikasi ditolak, SEMAR gagal
  tertutup: jalur Mandor berhenti sampai proses dimulai ulang
  dengan kunci yang benar, perintah lokal tetap jalan. Bridge
  contoh wajib versi yang sama dengan SEMAR.
- Yang dikirim ke bridge hanya tujuan Bos + nama aplikasi izin +
  daftar bentuk perintah. Isi berkas sandbox, audit, token HUD,
  sidik suara, dan keadaan desktop tidak pernah dikirim. Tujuan
  diteruskan bridge ke penyedia AI — jangan tulis kata sandi atau
  rahasia sebagai tujuan.
- Seluruh rencana divalidasi ulang lokal sebelum langkah pertama:
  satu langkah terlarang (shell/hapus/sandi/uang/URL lokal)
  menolak seluruh rencana. `berhenti`/`reset` tidak boleh datang
  dari AI, klik koordinat, tangkap layar, dan notifikasi tidak
  ditawarkan ke rencana; baca/daftar dari AI naik kelas berisiko
  dan menunggu persetujuan Bos; tombol yang boleh ditekan rencana
  hanya daftar pendek
  (enter/tab/esc/panah/ctrl+c/ctrl+s dan sejenisnya).
- Anggaran: maks 8 langkah, maks 2 berisiko, maks 60 detik per
  rencana, pratinjau kedaluwarsa 5 menit dan sekali pakai.
  Anggaran itu dikirim ke bridge sebagai sisa anggaran dan tidak
  bisa dinaikkan balasan bridge. Permintaan membawa `id_tugas` dan
  versi protokol eksplisit; ringkasan kegagalan yang boleh dikirim
  ke bridge hanya kosakata tertutup (jenis kegagalan, nomor
  langkah, label perubahan keadaan) — bukan isi layar/berkas, dan
  laporan kegagalan bukan permintaan rencana baru.
- Routing hemat token: tujuan yang sebenarnya perintah katalog,
  follow-up, atau majemuk lokal dijalankan lokal tanpa panggilan
  AI; tujuan ambigu ("bantu saya", "kerjakan itu", pilihan "atau"
  yang belum diputuskan) diminta klarifikasi, bukan ditebak AI;
  tujuan memuat kata terlarang (hapus/sandi/uang dan sejenisnya)
  tidak diteruskan ke bridge. Tujuan bahasa bebas sederhana
  dirutekan ke tingkat model kecil, yang struktural kompleks
  (banyak tujuan/kendala/ketergantungan/kata perencanaan) atau
  multi-langkah berurutan (mis. ringkas dokumen lalu buat
  laporan dan kirim) ke tingkat kuat; bridge memilih model lewat `MANDOR_MODEL_KECIL` /
  `MANDOR_MODEL_KUAT` (bawaan keduanya `MANDOR_MODEL` yang sama).
  Routing hanya optimasi biaya, bukan otoritas: semua jalur tetap
  melewati policy izin yang sama. Perintah teks yang meleset dari
  katalog dan layak Mandor mengisi kotak Tujuan di HUD; Bos tetap
  klik "Minta rencana" dan "Jalankan" sendiri, tidak ada
  pengiriman diam-diam, dan suara tetap lokal. `semar routing
  <tujuan...>` menampilkan rute dan byte payload tanpa mengirim
  apa pun.
- Konteks padat: permintaan rencana hanya membawa subset bentuk
  perintah yang relevan dengan tujuan (shell/coding hanya bila
  tujuan menyinggung berkas/kode/perintah, unduh hanya bila ada
  tautan, dan seterusnya) plus aturan ringkas. Permintaan patch
  tidak mengulang tujuan/perintah/aturan: cukup hash konteks +
  ACK sesi acak yang mengikat id tugas, tingkat, dan epoch
  privasi (hash konteks bergaram acak per tugas);
  bridge memakai sesi rencana yang cocok persis atau menolak
  bersih (bridge mulai ulang/sesi hilang membuat patch berhenti
  jujur, konteks penuh tidak dikirim ulang diam-diam). Payload
  patch SEMAR ke bridge memang padat dan terukur; token penyedia
  nyata tetap bergantung cache/sesi penyedia karena bridge contoh
  menyusun ulang prompt dari sesi tersimpan.
- Anggaran token per tugas: setiap panggilan rencana/patch/laporan
  direservasi sebelum dikirim dari byte payload final (estimasi
  byte/4 + plafon keluaran tingkat), satu ledger per tugas yang
  tidak direset retry/replan/eskalasi, dan kegagalan/timeout
  tidak gratis. Plafon bawaan 6.000 token estimasi per tugas,
  diatur `--anggaran-token N`; anggaran habis menghentikan jalur
  Mandor dengan jujur sementara perintah lokal aman tetap jalan.
  Perintah `pemakaian token` dan panel HUD menampilkan byte
  payload, jumlah panggilan, tingkat, dan estimasi berlabel
  estimasi — bukan token penyedia. Audit pemakaian hanya
  angka/kode; tujuan tidak pernah masuk audit. Ledger sesi
  mengingat sidik jari tugas yang sudah selesai (maks 65.536
  tugas bridge per sesi) supaya id tugas lama tidak pernah
  mendapat anggaran segar lagi; sesudah batas itu tugas bridge
  baru ditolak jujur dan jalan keluarnya mulai ulang SEMAR,
  sementara perintah lokal tetap jalan.
- Mode privasi lokal: `mode privasi nyala` (atau flag
  `--privasi-lokal` saat serve/mandor) mematikan seluruh egress
  bridge — rencana, patch, dan laporan kegagalan nol panggilan —
  sementara perintah katalog/follow-up lokal dan HUD tetap jalan.
  Menyalakan di tengah run membatalkan pratinjau/kelanjutan dan
  persetujuan menunggu dari epoch lama, patch berikutnya berhenti
  jujur, dan suara cloud HUD dimatikan (suara lokal saja). `mode privasi mati`
  membuka egress lagi sehingga berisiko dan wajib izin pemilik
  (suara pemilik tetap mutlak); rencana AI, alias, perintah
  majemuk, dan follow-up tidak bisa mengubah saklar ini, dan
  saklar tidak ditawarkan ke AI. Keadaan saklar tersimpan di
  sandbox; berkas keadaan yang rusak diperlakukan paling
  restriktif (privasi nyala), jadi mulai ulang tidak membuka
  egress diam-diam. `mode privasi status` menampilkan keadaan.
- AI tidak bisa menyetujui langkahnya sendiri, dan suara mutlak
  Bos tidak diwariskan ke langkah buatan AI: langkah rencana
  selalu masuk sebagai teks yang menunggu persetujuan Bos.
- Audit rencana hanya hitungan langkah, tidak pernah tujuan atau
  isi langkah. Ringkasan AI ditandai "Usulan Mandor" dan tidak
  dibacakan keras-keras; yang mengikat adalah langkah persisnya.
- Hasil langkah baca/daftar tidak dikembalikan ke AI dalam satu
  rencana; rencana yang bergantung pada isi yang belum diketahui
  harus dipecah Bos jadi dua tujuan. Sesudah langkah membaca
  konten tak tepercaya (isi berkas, judul jendela, nama elemen,
  dialog), langkah berikutnya dalam rencana yang sama wajib izin
  Bos walau biasanya sepele — konten yang dibaca tidak pernah
  menjadi instruksi dan tidak bisa menambah langkah.

## Suara

Bos memberi perintah dengan suara, SEMAR menjawab bersuara — di HUD
browser yang sama, Bahasa Indonesia, tanpa API key:

1. Jalankan `semar serve`, buka tautan HUD di **Chrome atau Edge**
   terbaru (browser lain umumnya tidak punya pengenalan suara).
2. Klik **"Bicara ke SEMAR"**, izinkan mikrofon sekali, lalu ucapkan
   perintah, contoh "Semar, status" atau "daftar file". Transkrip
   tampil di layar dan masuk parser yang sama persis dengan teks:
   yang sepele langsung jalan, yang berisiko langsung dijalankan
   karena suara Bos adalah persetujuannya, yang terlarang tetap
   ditolak.
3. SEMAR membacakan ringkasan jawabannya (suara `id-ID` browser).
   Ringkasan lisan tidak pernah membacakan isi berkas, daftar berkas,
   teks notifikasi, URL, hash, atau token.
4. Mode **"Dengar terus"** (opsional, mati secara bawaan): SEMAR
   mendengarkan terus dan hanya memproses ucapan yang diawali
   panggilan "Semar, …".
5. Tombol **"Tahan untuk bicara"**: tahan untuk mendengar, lepas
   untuk berhenti. Gunungan di HUD menunjukkan keadaan Semar:
   diam, mendengar (menyala), atau berhenti darurat (memucat merah).
   Berhenti darurat memotong dengar seketika.
6. `semar say <teks>` membacakan teks lewat TTS sistem (espeak-ng
   suara `id` di Linux, SAPI di Windows, `say` di macOS);
   `semar voice-check` melaporkan kesiapan suara di mesin ini.

**Suara Bos mutlak.** Aksi berisiko yang diucapkan Bos langsung
dijalankan tanpa klik, dan kata "ya/setujui/oke jalankan" lewat
suara menyetujui aksi berisiko terbaru yang menunggu persetujuan
(misalnya yang diminta lewat teks). Klik di HUD tetap tersedia.
Yang selalu ditolak tetap ditolak dari suara juga: shell bebas,
hapus, kata sandi/login, uang, dan URL lokal/privat. Catatan jujur: tanpa sidik suara terdaftar, SEMAR belum bisa
membedakan suara Bos dari suara orang lain, TV, atau rekaman di
ruangan yang sama — siapa pun yang terdengar mikrofon bisa
memerintah. Daftarkan sidik suara untuk mempersempitnya. Mode "Dengar terus" karena itu mati
secara bawaan; nyalakan hanya bila ruangan terkendali.

Panggilan dan sidik suara:

- Mode **"Dengar terus"**: panggil "Semar" saja, SEMAR membuka
  jendela perintah 8 detik ("Ya, Bos"); satu perintah per jendela,
  lalu panggil lagi. "berhenti" selalu lolos tanpa panggilan.
  Selama SEMAR bicara, ucapan diabaikan supaya ia tidak memerintah
  dirinya sendiri.
- **Sidik suara Bos** (opsional): klik "Daftarkan suara Bos", ucapkan
  "Semar, ini Bos" tiga kali. HUD mengambil ciri spektral kasar
  (16 pita frekuensi) selama mikrofon aktif — yang dikirim vektor
  angka, bukan audio — dan profilnya disimpan privat di sandbox
  dengan checksum. Sesudah terdaftar, perintah suara hanya diterima
  dari suara yang cocok; lima kegagalan berturut-turut mengunci
  suara 60 detik. "berhenti" dan perintah teks selalu jalan;
  reset tidak pernah lewat suara (klik Reset di HUD), supaya
  berhenti darurat tidak bisa dibatalkan orang lain di ruangan.
  Jujur: ini penyaring kemiripan suara, bukan autentikasi —
  rekaman suara Bos di ruangan yang sama masih bisa lolos, dan
  mikrofon/ruangan yang sangat berbeda bisa menolak Bos sendiri
  (daftar ulang atau hapus sidik suara di HUD).
- **Tray**: judul tab dan gunungan HUD menunjukkan keadaan
  (diam/mendengar/berhenti), baris status tray di HUD, dan
  `semar tray` mencetak menu tray. Ikon tray native sistem operasi
  belum ada; HUD yang terbuka adalah wajahnya, tab tertutup berarti
  mikrofon mati.

Privasi audio: HUD mencoba mode pengenalan suara lokal
(on-device, paket bahasa `id-ID`) lebih dulu di browser yang
mendukungnya. Bila tidak tersedia, HUD meminta konfirmasi eksplisit
sebelum memakai mode cloud, karena mode cloud mengirim audio ke
layanan browser (Google di Chrome, Microsoft di Edge) dan butuh
internet. Label mode aktif selalu tampil di HUD. Suara jawaban
dipilih yang lokal lebih dulu bila ada.

## Klasifikasi aksi

Sepele — langsung jalan tanpa izin:

- `status`
- `berhenti` / `stop` (berhenti darurat)
- `notifikasi <teks>` / `notify <teks>`
- `daftar file` / `list file` (isi sandbox)
- `baca <path>` / `read <path>` (hanya di dalam sandbox)
- `buka <aplikasi>` / `open <aplikasi>` (hanya aplikasi daftar izin)
- `kursor <x> <y>` (gerakkan mouse), `gulir atas|bawah [jumlah]`
- `fokus <aplikasi>` (aplikasi daftar izin)
- `volume naik|turun|bisu`, `volume status` / `status volume`
- `pengaturan [umum|wifi|bluetooth|suara|tampilan|baterai|privasi]`
- `daftar jendela` / `list windows`, `jendela aktif` / `active window`
- `daftar elemen` / `list elements` (elemen aksesibilitas terbaca;
  isi kolom tidak pernah ditampilkan). Catatan rilis ini: backend
  aksesibilitas belum ada di platform mana pun, jadi perintah elemen
  saat ini gagal dengan pesan jelas (lihat Residu).

Berisiko — wajib persetujuan eksplisit sekali pakai:

- `buat file <path> <isi...>` / `create file <path> <isi...>`
  (juga `tulis`/`write`). Berkas baru saja; berkas yang sudah ada
  tidak pernah ditimpa.
- `buka https://...` — hanya host publik; URL lokal/privat/metadata
  dan pengkodean IP non-kanonik selalu ditolak. Membuka URL berdampak
  keluar (GET bisa memicu aksi di situs yang sudah login), jadi
  wajib izin.
- `reset` / `pulihkan` lewat perintah teks. Tombol Reset di HUD
  (klik fisik pemilik token) tetap langsung.
- `ketik <teks>` — mengetik di aplikasi yang sedang fokus.
- `tekan <tombol>` — contoh `tekan enter`, `tekan ctrl+c`.
  Semua combo win/super/cmd dan ctrl+alt, alt+f2, alt+f4, dan
  shift+delete selalu ditolak.
- `klik [kiri|kanan] [ganda] [x y]` (klik tengah ditolak)
- `tutup <aplikasi>` (aplikasi daftar izin)
- `aktifkan tombol <nama>` / `activate button <name>` — elemen harus
  ditemukan tepat satu dengan peran + nama persis sebelum izin
  diminta; identitas elemen persisnya (aplikasi, jendela, batas)
  diikat ke hash persetujuan dan dicari ulang tepat sebelum jalan.
  Nol hasil, ambigu, nonaktif, atau tersembunyi ditolak. Nama elemen
  berbahaya (hapus/delete, bayar/pay/transfer, login/password/sandi,
  kirim/send/submit, confirm/konfirmasi, masuk, keluar, dan
  sejenisnya) selalu ditolak, termasuk dari suara — juga bentuk
  berimbuhannya (penghapusan, penjualan, pembelian, penarikan),
  frasa dua kata (Sign In), dan
  penyamaran Unicode (aksen, fullwidth, homoglyph, huruf terpisah
  seperti `H a p u s`). Tombol konfirmasi generik tanpa objek
  (OK/Ya/Lanjut/Setuju/Izinkan/Allow/Approve/Authorize/Grant/Yes/
  Continue) juga selalu ditolak karena konteks dialognya tidak
  diketahui.
- `ketik di kolom <nama> <teks...>` / `type in field <name> <text...>`
  (nama ber-spasi ditulis berlapis kutip). Aturan elemen yang sama.
- Grounding deskriptif (belum dirilis): `klik tombol simpan yang
  biru di kanan bawah`, `click the blue save button`, `isi kolom
  email yang di atas dengan <teks>`, `centang kotak notifikasi di
  bawah formulir`, `pindah ke tab kedua dari kiri`. Deskripsi
  menyebut peran/label/warna/posisi relatif/konteks jendela-panel;
  resolver deterministik offline menyaring keras dulu (konteks,
  peran, terlihat/aktif, bukan terlarang), lalu memberi skor bobot
  tetap (label 0,40; peran 0,20; konteks 0,20; posisi relatif
  jendela 0,15; warna 0,05 — warna bukan identitas). Kandidat hanya
  dipilih bila skornya minimal 0,35 dan selisihnya dari kedua
  minimal 0,15; ambigu menjadi klarifikasi terenumerasi
  (label/peran/konteks, tanpa koordinat), tidak ketemu/lemah
  dilaporkan jujur tanpa aktivasi. Terpilih tetap berisiko: izin
  persis yang sama, sidik jari elemen diverifikasi ulang sebelum
  aktivasi, dan kandidatnya masuk konteks follow-up ("yang itu",
  "bukan yang itu") yang kedaluwarsa saat keadaan berubah. Nama
  berbahaya/konfirmasi generik tetap BLOCK walau paling cocok,
  termasuk penyamaran Unicode/spasi; deskripsi injeksi tidak
  mengubah policy. Perencana/AI hanya menyebut deskripsi, tidak
  pernah menerima/mengirim koordinat mentah. Screenshot tidak
  pernah otomatis dari jalur ini: ia tetap jalan terakhir atas
  perintah eksplisit berizin. Backend aksesibilitas nyata belum
  tersambung, jadi jalur nyata saat ini gagal jujur "backend
  elemen belum tersambung"; resolver teruji pohon sintetis dan
  backend pencatat, bukan mesin asli.
- Unduh/jalankan tidak diblokir karena namanya (keputusan
  pemilik): elemen `Unduh`/`Download`/`Install`/`Pasang`/`Run`/
  `Jalankan` berisiko wajib izin eksplisit sekali pakai terikat
  aksi persis (nama elemen dan jendela ditampilkan), sesudah
  disetujui jalan. Perintah `unduh https://...` /
  `download https://...` berisiko dengan URL berkas ditampilkan
  persis; `jalankan <aplikasi-daftar-izin>` / `run <aplikasi>`
  berisiko terikat nama aplikasi persis. Yang tetap BLOCK: hapus,
  kata sandi/OTP, uang/bayar/transfer, dan URL lokal/privat —
  unduh dari URL lokal/privat BLOCK karena URL-nya, bukan
  unduhnya.
- PowerShell/CMD/terminal/coding berizin (keputusan pemilik):
  `powershell <perintah>`, `cmd <perintah>`,
  `terminal [cwd=<dir>] <perintah>`, `jalankan perintah/skrip
  <...>` adalah aksi BERISIKO wajib izin eksplisit sekali pakai
  terikat perintah persis yang ditampilkan penuh sebelum jalan
  (perintah, direktori kerja, batas waktu 60 detik, batas
  keluaran 32 KiB), dari perintah pemilik langsung maupun rencana
  AI; AI tidak bisa menyetujui langkah shell-nya sendiri, suara
  pemilik menyetujui perintah persis yang diucapkan/ditampilkan.
  Coding: `tulis/ubah berkas <path-absolut> <isi>` menulis di luar
  sandbox berisiko berizin per berkas path persis; menjalankan
  skrip/build lewat shell berizin. Tetap BLOCK di dalam perintah
  shell: penghapusan massal/format (`rm -rf`, `del /s`, `format`,
  `Remove-Item -Recurse` paksa), kata sandi/OTP, uang/transfer,
  mematikan audit/guard SEMAR, mengubah berkas token/kunci, dan
  sudo/runas. Berkas operasional Windows tetap BLOCK walau
  disetujui: `C:\Windows`, System32/SysWOW64, WinSxS, registry
  sistem HKLM, layanan sistem, driver, BCD/boot, berkas sistem
  tersembunyi, dan Program Files; deteksi menormalisasi case,
  slash, `%SystemRoot%`/`%windir%`, jalur relatif yang lolos ke
  sana, nama pendek 8.3, awalan jalur panjang UNC, pemisah shell
  yang menempel, sisipan kutip/backtick/caret di tengah token,
  dan symlink/junction menuju sana (termasuk nama polos tanpa
  slash di direktori kerja). Flag encoded PowerShell termasuk
  singkatannya (`-e`/`-ec`/`-en`) juga BLOCK. Izin shell hanya
  di luar wilayah itu.
- Replan patch terbatas: langkah non-destruktif yang gagal
  verifikasi sesudah retry deterministik dapat meminta patch
  pengganti sufiks ke bridge Mandor (maks 2 kali per run, anggaran
  sama 8 percobaan/2 berisiko/60 detik, deadline bridge
  min(15 detik, sisa)). Patch hanya boleh mengulang langkah rencana asli
  tervalidasi sebagai tuple persis (jenis/sub-jenis, aplikasi,
  path, URL utuh, teks, elemen, dan nilai numerik sebagai satu
  kesatuan langkah itu); campuran bidang antar-langkah ditolak. Satu langkah di luar amplop menolak seluruh patch dan
  mengakhiri run. Permintaan patch kosakata tertutup tanpa
  judul/isi/nama berkas, nonce sekali pakai + id tugas + hash
  rencana, respons parser ketat. Semua langkah patch memaksa
  taint dan wajib izin baru sekali pakai dengan ringkasan
  Akan/Tidak akan konteks patch. Taint penuh: semua diff
  observasi non-kosong men-taint, kandidat follow-up ter-taint
  wajib izin, ulangi rencana ter-taint mulai ter-taint, dan taint
  tidak lepas di tengah run.
- `tangkap layar <path.png>` / `screenshot <path.png>` — hanya berkas
  .png baru di dalam sandbox, tidak menimpa. Isi layar bisa sensitif,
  karena itu berisiko dan wajib izin (suara Bos tetap mutlak).

Selalu ditolak (BLOCK):

- Perintah tak dikenal; corpus shell berbahaya dan berkas
  operasional Windows di dalam shell/coding berizin.
- Hapus berkas, kata sandi/login, dan segala urusan uang.
- Path di luar sandbox: absolut, `..`, backslash, symlink, nama
  cadangan Windows, aliran data alternatif NTFS (`:`), berkas audit
  dalam kapital apa pun, karakter tak terlihat (bidi/zero-width).
- URL non-https, URL berkredensial, URL lokal/privat, aplikasi di
  luar daftar izin.
- Interpreter dan alat serbaguna (python/pythonw, powershell, cmd,
  sh, bash, node, wscript, rundll32, curl, git, skrip .bat/.ps1/.sh,
  dan sejenisnya) sebagai aplikasi daftar izin, termasuk lewat
  symlink ke interpreter.

## Katalog harian offline

Perintah harian berikut deterministik dan offline: tidak ada
panggilan jaringan baru. Daftar lengkapnya satu tabel di
`src/catalog.rs`, ditampilkan perintah `daftar perintah` dan
`semar --help` dari tabel yang sama. `cek perintah <...>`
(dry-run) menunjukkan klasifikasi tanpa menjalankan apa pun.

- Tab: `pindah ke tab berikutnya/sebelumnya`, `pindah ke tab 3`
  (sepele); `tutup tab ini`, `salin judul tab`, `salin url tab`
  (berisiko). URL hanya disalin bila benar-benar terbaca di
  judul jendela dan hostnya publik; SEMAR tidak memanen bilah
  alamat. Isi clipboard tidak masuk audit/receipt.
- Jendela: `aktifkan jendela <nama>` (sepele, ambigu ditolak);
  `tutup jendela yang sedang aktif` (berisiko).
- Folder: `buka folder unduhan`, `daftar folder dokumen`,
  `cari berkas <kata> [di unduhan|dokumen]` (sepele, metadata
  saja). Folder hanya aktif bila operator mengizinkan saat
  start: `--allow-dir unduhan=/path/absolut`. Folder itu
  hanya-baca dan identitasnya di-pin; pencarian rekursif
  terbatas, tanpa symlink, tanpa membaca isi berkas.
  `buka folder` menampilkan daftar isi, bukan membuka file
  manager.
- Rename: `ganti nama berkas <lama> menjadi <baru>` (berisiko,
  sandbox saja, tidak menimpa, perubahan ekstensi ditampilkan
  persis; undo membalikkan nama).
- Sistem: `atur volume ke 50 persen`, `bisukan suara`,
  `atur kecerahan layar ke 70 persen` (lantai aman 10 persen),
  `putar musik`, `jeda musik`, `lagu berikutnya`,
  `lagu sebelumnya`, `aktifkan mode gelap`, `kunci layar`
  (semua sepele; kunci layar tidak mengetik sandi),
  `aktifkan jangan ganggu 30 menit` (berisiko, berkedaluwarsa
  dan mati sendiri), `matikan jangan ganggu`,
  `status jangan ganggu`.
- Waktu: `sekarang jam berapa dan tanggal berapa`,
  `baterai tinggal berapa persen`, `briefing pagi` (sepele;
  kalender dan cuaca belum terhubung dan diakui, tidak
  dikarang). `timer 5 menit istirahat`,
  `ingatkan saya 10 menit untuk minum obat`,
  `alarm jam 07.00 bangun` (berisiko) hanya notifikasi lokal
  deklaratif — tidak pernah menyimpan perintah untuk
  dieksekusi. `daftar pengingat`, `batalkan timer <id>`.
  Pengingat persisten di sandbox; yang terlewat saat SEMAR
  berhenti dilaporkan saat jalan lagi. Offset zona:
  `--tz-offset +07:00` (bawaan terdeteksi dari sistem).
- Catatan: `catat <teks>` (berisiko, append ke `catatan.txt`
  sandbox), `catatan terakhir` (sepele).
- Tangkapan layar: `ambil screenshot sekarang`,
  `screenshot jendela [path.png]`,
  `screenshot area x y lebar tinggi [path.png]` (berisiko,
  sandbox saja, tidak menimpa). `bandingkan keadaan jendela`
  melaporkan perubahan jendela/volume sejak pemeriksaan
  terakhir tanpa judul mentah.
- Majemuk: maks 4 langkah dipisah `lalu`/`kemudian`/`dan`
  (argumen teks tidak dibelah). BLOCK di langkah mana pun
  membatalkan semuanya sebelum eksekusi; izin per langkah
  berisiko, tidak borongan.
- Alias: `buat alias malam = aktifkan mode gelap`,
  `daftar alias`, `cabut alias malam` (buat/cabut berisiko).
  Berkas alias wajib di luar sandbox lewat
  `--alias-file BERKAS`; tanpa flag itu alias menolak jujur.
  Setiap jalan parse + klasifikasi ulang penuh, tanpa rantai;
  alias yang mengembang ke BLOCK ditolak saat dibuat dan saat
  jalan; nama alias tidak boleh menimpa kata kerja bawaan.
- Log perintah tak dikenal/majemuk/alias berkode alasan +
  bytes + source, tanpa teks mentah atau hash frasa pendek.

Dukungan platform katalog, jujur: Linux backend utama
(`pactl`, `brightnessctl`, `gsettings` GNOME untuk jangan
ganggu/mode gelap, `playerctl`, `loginctl`/`xdg-screensaver`,
`wl-copy`/`xclip`/`xsel`, ImageMagick untuk screenshot
jendela/area X11; Wayland menolak jendela/tab/screenshot
jendela-area dengan pesan jelas). macOS sebagian: clipboard
`pbcopy`, volume persen, mode gelap, notifikasi generik;
kunci layar, media, kecerahan, jangan ganggu, baterai, dan
screenshot jendela/area belum tersedia dan gagal tertutup.
Windows: clipboard dan kunci layar gagal tertutup (butuh FFI
baru yang sengaja tidak ditambah), katalog lain belum
tersedia. Baterai hanya Linux dari `/sys/class/power_supply`.
Backend yang tidak ada selalu disebut namanya beserta
targetnya, tidak pernah pura-pura sukses.

Playbook (rangkaian perintah tersimpan) ditunda dan belum
tersedia: itu otoritas tersimpan tertinggi dan butuh desain
persetujuan tersendiri.

## Memori berlapis lokal

SEMAR bisa mengingat hal kecil atas perintah pemilik langsung
(teks berizin sekali pakai, atau suara pemilik): `ingat warna
favorit adalah biru`, `lihat memori warna favorit`,
`ubah memori warna favorit menjadi hijau`, `lupakan warna
favorit`, `lihat memori` / `jelajahi memori` (penjelajah per
lapisan), `perbaiki memori` (buang entri rusak yang
dikarantina, entri sehat tetap hidup), dan `hapus semua
memori` (terverifikasi kosong sesudah dibaca ulang).
Awalan sopan juga jalan: `tolong ingat alergi saya adalah
udang`. Bentuk Inggrisnya juga jalan:
`remember ... is ...`, `list memories`, `forget ...`.

Tiga lapisan: sesi (RAM saja, kedaluwarsa bawaan 12 jam),
preferensi, dan fakta (keduanya persisten di sandbox).
`ingat sementara fokus adalah rapat` masuk sesi;
`ingat preferensi tema adalah gelap` dan kunci berisi
"favorit" masuk preferensi; sisanya fakta. TTL hanya dari
sintaks eksplisit: `ingat fokus adalah rapat selama 30 menit`
atau `... kedaluwarsa dalam 2 jam` (maks 365 hari). Isi
jadwal berulang tidak dijadikan TTL: `ingat jadwal obat
adalah tiap pagi selama 2 jam` menyimpan nilai itu utuh.
Kunci yang sama tidak pernah ditimpa diam-diam: perintah ingat
kedua ditolak dengan klarifikasi, perubahan hanya lewat
`ubah memori ... menjadi ...`. Kunci sama boleh hidup di
lapisan berbeda; bacaan tanpa lapisan memakai sesi di atas
preferensi di atas fakta, sedangkan ubah/lupakan yang ambigu
antar-lapisan meminta lapisan disebut.

Alias bertipe: `ingat folder proyekku adalah proyek` dan
`ingat browserku adalah firefox`, lalu `buka folder proyekku`
dan `buka browserku` menyelesaikan rujukan itu secara lokal.
Memori bukan izin: alias folder hanya jalan bila foldernya
memang folder izin operator (`--allow-dir`) yang sama, alias
aplikasi hanya ke aplikasi daftar izin, dan mengingat sesuatu
tidak pernah mengizinkan hapus, shell, atau unduh. Isi memori
adalah data tersimpan, bukan instruksi: nilai yang berbunyi
seperti perintah tidak mengubah policy apa pun.

Hanya pemilik langsung yang menulis memori. Rencana AI, alias,
perintah majemuk, dan follow-up tidak bisa membaca atau
menulis memori, dan teks berniat memori yang salah bentuk
tidak ditawarkan ke bridge. Rahasia diredaksi sebelum
disimpan hanya bila rentangnya pasti; nilai berlabel rahasia
yang tidak pasti ditolak utuh, bukan diklaim diredaksi.
Kunci berlabel rahasia (password/token/sandi, kata kunci
wifi, passcode, auth, kode verifikasi, dan varian
leet/typo-nya) ditolak, alias tidak boleh bernilai kata
kendali (setujui/batalkan/berhenti), audit hanya mencatat
hash kunci, dan memori tidak
pernah masuk payload bridge — mode privasi nyala maupun mati,
byte memori ke bridge selalu nol. Batas: kunci maks 64 byte,
nilai maks 512 byte, maks 256 entri dan 64 KiB total.
Penjelajah HUD hanya menampilkan hitungan per lapisan, tanpa
kunci atau nilai.


## Cara pakai

Butuh Rust (cargo). Tidak ada dependensi crate eksternal; program bantu runtime per platform dinyatakan di bagian Residu.

```sh
cargo build --release

# Jalankan HUD lokal. Folder sandbox dibuat bila belum ada.
./target/release/semar serve --sandbox ~/semar-sandbox \
    --allow-app firefox=/usr/bin/firefox \
    --allow-app chrome=/usr/bin/google-chrome

# Mandor terpasang (bridge lokal berjalan lebih dulu):
SEMAR_MANDOR_TOKEN=<token-bersama> ./target/release/semar serve \
    --sandbox ~/semar-sandbox --mandor-url http://127.0.0.1:8791/plan
SEMAR_MANDOR_TOKEN=<token-bersama> ./target/release/semar mandor \
    --sandbox ~/semar-sandbox --mandor-url http://127.0.0.1:8791/plan \
    siapkan catatan rapat

# Bukti ujung-ke-ujung tanpa membuka apa pun di mesin:
./target/release/semar demo

# Klasifikasi saja, tidak menjalankan apa pun.
# Kode keluar: 0 sepele, 2 berisiko, 3 block.
./target/release/semar check buat file catatan.txt halo

# SEMAR membacakan teks lewat TTS sistem / cek kesiapan suara:
./target/release/semar say "Halo Bos, saya Semar."
./target/release/semar voice-check

# Kendali HUD yang sedang berjalan: salin token sesi dari tautan
# HUD keluaran serve ke berkas token.txt (satu baris), lalu
# chmod 600 token.txt — di Unix berkas token wajib berkas biasa
# berizin 0600 (bukan symlink/hardlink/FIFO, maks 4096 byte) atau
# ditolak; di Windows bukan symlink/hardlink dan ACL-nya tanggung
# jawab pemilik. Port
# dari tautan yang sama. serve tidak menulis berkas token sendiri.
# Token tidak pernah lewat --token di baris perintah (terlihat di
# daftar proses); flag itu ditolak, pakai --token-file/SEMAR_TOKEN.
./target/release/semar stop --port 12345 --token-file token.txt
./target/release/semar reset --port 12345 --token-file token.txt
```

`serve` mencetak tautan HUD seperti
`http://127.0.0.1:<port-acak>/#token=<token-sesi>`. Buka tautan itu di
browser. Token berada di fragment URL sehingga tidak terkirim ke server
saat halaman dimuat; halaman membacanya lalu menghapusnya dari bilah
alamat. Simpan token itu seperti kata sandi sesi: siapa pun yang
memegangnya dan bisa menjangkau loopback mesin ini punya kendali
penuh, termasuk meminta dan menyetujui aksi berisiko lewat API.
Persetujuan adalah konfirmasi aksi persis, bukan pemisahan
otorisasi dari pemegang token.

Di HUD, ketik perintah lalu kirim. Untuk aksi berisiko dari teks, HUD
menampilkan transkrip perintah dan aksi persisnya (termasuk isi berkas
persis), beserta hash persetujuan dan waktu kedaluwarsanya. Ucapkan
"setujui" atau klik "Setujui dan jalankan sekali" untuk
menjalankannya, atau "Batalkan". Aksi berisiko yang diucapkan langsung
tidak menunggu: suara Bos adalah persetujuannya.
Tombol "Berhenti darurat" mencabut semua persetujuan yang menunggu dan
memblokir aksi baru sampai "Reset" ditekan.

## Cara kerja persetujuan

Setiap aksi berisiko didaftarkan sebagai persetujuan menunggu dengan
hash SHA-256 (implementasi sendiri, diuji terhadap vektor resmi) atas
encoding kanonik aksi persis + waktu kedaluwarsa (120 detik) + nonce
acak. Menyetujui berarti menyerahkan hash itu: persetujuan diambil dan
dihanguskan secara atomik, jadi replay dan persetujuan paralel dengan
hash yang sama hanya bisa menang satu kali. Hash untuk aksi lain tidak
bisa dipakai menggantikan aksi ini, dan yang kedaluwarsa ditolak.
Antrian persetujuan hanya hidup di memori; me-restart SEMAR tidak
melanjutkan persetujuan lama.

## Verifikasi sesudah aksi

Sesudah aksi dijalankan, SEMAR membaca ulang keadaan sebisanya dan
melaporkan jujur: **terverifikasi** atau **tidak terverifikasi**
beserta alasannya. Hasil tidak terverifikasi tidak diklaim sukses
penuh. Di luar loop rencana tidak ada pengulangan otomatis; di
dalam loop pun pengulangan hanya untuk aksi sepele yang aman
diulang (lihat "Loop observasi, receipt, dan follow-up") —
mengulang aksi yang mungkin sudah berdampak lebih berbahaya
daripada melaporkannya.

- Fokus aplikasi: jendela aplikasi itu yang berfokus sesudahnya.
- Tutup aplikasi: tidak ada lagi jendela aplikasi itu.
- Volume: persen/keadaan bisu berubah searah aksi.
- Aktifkan tombol: keadaan elemen berubah atau elemen hilang.
- Ketik di kolom: isi kolom memuat teks persis yang diketik.
- Tangkap layar: PNG sah (magic, chunk, CRC, dimensi, batas ukuran
  diperiksa murni) dan berkas tertulis utuh di sandbox.

Keadaan yang dibaca terlalu lambat dianggap basi dan tidak
membuktikan apa-apa. Bila backend tidak bisa membaca keadaan
(misalnya program bantu tidak terpasang), laporannya tidak
terverifikasi, bukan sukses.

## Loop observasi, receipt, dan follow-up

Rencana Mandor dijalankan sebagai loop tertutup, satu langkah
sekali jalan: keadaan dibaca, langkah dijalankan (berisiko tetap
menunggu izin Bos atas aksi persisnya), keadaan dibaca ulang, lalu
hasilnya diverifikasi terhadap invariant langkah itu. Vonisnya
**terverifikasi**, **gagal**, atau **tidak terverifikasi** —
dinyatakan apa adanya. Langkah yang gagal atau tidak terverifikasi
menghentikan sisa rencana; tidak ada klaim sukses dan tidak ada
rencana pengganti yang disusun sendiri. Pengulangan otomatis hanya
untuk aksi sepele yang mengulanginya tidak menggandakan dampak
(fokus aplikasi, buka pengaturan, status, status volume), maks dua
kali, hanya bila targetnya tidak berubah; aksi berisiko, volume,
dan buka aplikasi tidak pernah di-retry. Target elemen diikat
identitasnya sebelum izin diminta dan diperiksa ulang tepat
sebelum jalan: target berubah berarti izin baru dengan ringkasan
"Akan: … / Tidak akan: …", atau berhenti.

Tiap langkah yang jalan meninggalkan **receipt** di memori: id,
aksi, target yang disaring, keadaan sebelum/sesudah ringkas,
vonis verifikasi, dan kelas reversibelnya. Receipt tidak memuat
isi berkas/layar mentah dan menyaring pola rahasia (label kunci/
token/sandi dan rangkaian angka panjang diredaksi). Panel HUD
menampilkan status loop dan receipt terakhir sebagai teks.

Konteks follow-up minimal dan berkedaluwarsa memungkinkan tiga
perintah persis: `ulangi` (rencana/perintah terakhir, tetap lewat
gerbang izin yang sama), `batalkan` (membalik aksi reversibel
terakhir — hanya volume dan fokus aplikasi yang benar-benar bisa
dibalik; menimpa keadaan yang sudah berubah sesudahnya wajib izin,
receipt kedaluwarsa tidak bisa dibatalkan), dan `yang tadi`
(menunjuk kandidat terakhir; ambigu atau basi berarti SEMAR
bertanya, bukan menebak). Sisipan lain di kalimat yang sama bukan
follow-up dan tidak menjalankan apa pun.

## Sandbox dan audit

Semua baca/tulis berkas hanya di satu folder sandbox. Path harus
relatif, tanpa `..`, tanpa komponen symlink, dan hasil kanoniknya harus
tetap di dalam sandbox. Batas ukuran: perintah 4 KiB, isi tulis
16 KiB, baca 64 KiB, daftar 200 entri.

Kejadian dicatat terstruktur (waktu, kejadian, detail aman) ke
`.semar-audit.log` di dalam sandbox. Audit tidak pernah memuat isi
berkas, teks notifikasi, query URL, token sesi, atau hash persetujuan.
Untuk keadaan desktop, audit hanya memuat jenis aksi, aplikasi
(hanya bentuk aman `[A-Za-z0-9._-]` maksimal 64 byte; selain itu
diredaksi jadi ringkasan panjang), peran elemen, dan ringkasan
identitas pendek; sebagian catatan bersifat best-effort (kegagalan
tulis tidak menggagalkan aksi) dan berkas audit dirotasi pada
1 MB dengan satu generasi lama, jadi riwayat tertua terhapus
berkala. Tangkapan layar hanya dicatat jenis, ekstensi,
dan jumlah byte-nya, tidak pernah path-nya — tidak pernah judul
jendela, nama elemen, teks yang diketik, isi kolom, atau isi
tangkapan layar. Judul jendela dan nama elemen tampil di layar Bos
tetapi tidak dibacakan keras-keras.
Berkas audit sendiri tidak bisa dibaca/ditulis lewat perintah.

## Keamanan HUD

- Bind hanya `127.0.0.1` dengan port acak dari sistem operasi.
- Token sesi acak 32 byte dari sumber acak sistem operasi, wajib untuk
  semua POST, dibandingkan dengan waktu tetap.
- Header `Host` harus persis `127.0.0.1:<port>` (anti DNS-rebinding).
- Header `Origin`, bila ada, harus persis asal HUD ini (anti CSRF).
- POST wajib `application/json`; header dan body dibatasi ukurannya.
- CSP ketat dengan nonce per halaman, tanpa sumber daya luar; semua
  teks dinamis dirender sebagai teks, bukan HTML.
- Aplikasi dibuka langsung tanpa shell: path absolut dari konfigurasi
  ditambah argumen tetap dari konfigurasi. Pengguna tidak bisa
  menambah argumen. URL dibuka lewat pembuka bawaan sistem sebagai
  satu argumen utuh sesudah divalidasi.

## Residu dan batas jujur

- **TOCTOU:** di Linux/macOS baca/tulis sandbox membuka path
  bertingkat per komponen dengan `openat` + `O_NOFOLLOW`, jadi
  komponen yang ditukar jadi symlink di tengah jalan tidak bisa
  mengalihkan ke luar sandbox; hardlink ditolak. Di Windows jalur
  path biasa masih punya celah tukar yang sangat sempit. Rename
  di Windows mengandalkan kegagalan rename itu sendiri bila
  tujuan sudah ada (tidak pernah menimpa, termasuk tujuan yang
  muncul di tengah jalan), tetapi jendela tukar nama tetap ada:
  sumber yang ditukar berkas lain seukuran di antara pemeriksaan
  dan rename tidak terdeteksi, karena identitas sesudah di
  Windows hanya membandingkan panjang berkas. Jangan
  jalankan sandbox di folder yang bisa ditulis pihak tak tepercaya.
- **Suara bergantung browser.** Perintah suara memakai Web Speech API
  di Chrome/Edge; Firefox/Safari umumnya tidak mendukungnya dan HUD
  menonaktifkan tombol mikrofon dengan penjelasan. Mode cloud
  mengirim audio ke layanan browser (lihat bagian Suara); mode lokal
  on-device hanya ada di browser modern yang menyediakan paket
  bahasa Indonesia. Kualitas pengenalan dan suara `id-ID` di laptop
  Windows perlu dibuktikan di mesin itu sendiri.
- **Windows belum teruji.** Kode ditulis portabel sebisa mungkin dan
  penolakan path gaya Windows sudah ada, tetapi pembuka URL,
  SendInput, dan perilaku symlink di sana belum diverifikasi di
  mesin Windows.
- **Bukan autopilot.** Di luar Mandor, SEMAR tidak memahami bahasa
  bebas di luar bentuk perintah di atas dan tidak punya perintah
  shell, hapus, kata sandi, atau uang. Rencana Mandor pun hanya
  boleh berisi bentuk perintah itu dan tetap melewati gerbang yang
  sama. Tetapi ketik/tekan/klik yang disetujui di aplikasi GUI
  tetap bisa berdampak seperti tangan sendiri — menghapus, mengisi
  sandi, atau membayar — jadi persetujuan aksi persis adalah
  gerbangnya, bukan jaminan hasil. Langkah yang sendiri-sendiri
  aman bisa berbahaya berurutan (mis. buka browser lalu ketik URL
  lokal lalu enter); pratinjau rencana persis + persetujuan per
  langkah berisiko adalah pertahanan Bos di situ, baca rencananya.
  Pemeriksaan gabungan teks ketik berlaku dalam satu rencana;
  potongan yang dipecah ke beberapa rencana berurutan tetap harus
  dibaca Bos di pratinjau tiap rencana.
- **Mandor bergantung bridge + penyedia AI.** Tanpa bridge, SEMAR
  deterministik tetap jalan penuh. Kualitas rencana adalah kualitas
  model di bridge; SEMAR hanya menjamin bentuk, klasifikasi, dan
  gerbangnya, bukan kebijaksanaan rencananya. Tujuan Bos meninggalkan
  mesin ini lewat bridge ke penyedia AI.
- Token sesi yang bocor ke proses lokal lain berarti proses itu
  punya kendali penuh lewat API, termasuk menyetujui aksi berisiko
  yang dimintanya sendiri. Perlakukan tautan HUD seperti kredensial.
- Membuka aplikasi daftar izin adalah aksi sepele menurut desain:
  aplikasi itu dipercaya penuh begitu dibuka, termasuk apa pun yang
  aplikasi itu lakukan sendiri.
- Kontrol desktop Linux butuh `xdotool` (keyboard/mouse/jendela) dan
  `pactl` (volume); tanpa itu perintah desktop gagal dengan pesan
  jelas, tidak diam-diam. Di Windows keyboard/mouse memakai
  SendInput, fokus/tutup aplikasi mencari jendela berjudul persis
  nama aplikasi daftar izin. macOS: volume/pengaturan lewat osascript, keyboard ditolak
  (belum ada pemeriksa fokus), mouse belum tersedia. Jalur desktop Windows dan
  macOS belum teruji di mesin aslinya.
- **Keadaan desktop jujur per platform.** Di Linux/X11 daftar
  jendela/jendela aktif dibaca lewat `xdotool` + `xprop`, keadaan
  volume lewat `pactl`, dan tangkapan layar lewat `import`
  (ImageMagick) — program absolut tanpa shell; tanpa program itu
  perintahnya gagal dengan pesan jelas. **Elemen aksesibilitas di
  Linux belum tersedia**: butuh jembatan AT-SPI yang belum terpasang,
  jadi `daftar elemen`/`aktifkan tombol`/`ketik di kolom` dan
  grounding deskriptif di Linux gagal jujur ("backend elemen belum
  tersambung") sampai jembatan itu ada; logika resolver,
  persetujuan, dan verifikasinya sudah lengkap dan teruji lewat
  backend pencatat dan pohon sintetis.
  Wayland tidak didukung jalur X11 ini dan ditolak gagal tertutup
  (injeksi/tangkapan layar/fokus/tutup lewat X11 tidak dijalankan
  di sesi Wayland). Windows/macOS belum punya
  pembacaan jendela/elemen/volume/tangkapan layar (menolak dengan
  pesan jelas), dan belum ada aplikasi tray/Tauri — HUD browser
  adalah antarmukanya.
- **Nama elemen dan kelas jendela dinyatakan aplikasi sendiri.**
  Aplikasi jahat bisa menyamar dengan nama/kesamaan yang menipu;
  penolakan nama berbahaya dan pencocokan persis adalah daftar
  tolak, bukan jaminan identitas. Persetujuan aksi persis tetap
  gerbangnya. Id elemen dari backend aksesibilitas juga bisa berubah
  antar-snapshot di aplikasi tertentu; SEMAR membatalkan aksi bila
  identitasnya tidak sama persis saat dicari ulang.
- **Tangkapan layar sensitif.** Isinya bisa memuat apa pun yang
  terlihat, termasuk kata sandi yang sedang tampil. Berkasnya hanya
  di sandbox dan tidak pernah masuk audit, tetapi siapa pun yang
  bisa membaca sandbox bisa membacanya. OCR tidak dijalankan atas
  tangkapan layar.
- Sumber acak token/nonce memakai sumber acak sistem operasi
  (`/dev/urandom`, atau BCryptGenRandom di Windows) dan berhenti
  bila tidak tersedia; tidak ada cadangan yang bisa ditebak.
- **Kunci satu instans sesudah crash.** Satu sandbox hanya dilayani
  satu instans SEMAR. Di Windows/macOS folder kunci
  `.semar-instance.lock` di dalam sandbox tidak dibuang otomatis
  sesudah proses mati mendadak (crash/listrik padam), supaya instans
  yang sebenarnya masih hidup tidak pernah ditimpa: bila yakin tidak
  ada SEMAR berjalan, hapus folder kunci itu manual lalu mulai lagi.
- **Modul wake dan tahan-untuk-bicara Rust adalah mesin acuan.**
  Logika panggilan "Semar" dan tahan-untuk-bicara di modul Rust-nya
  lengkap dan teruji, tetapi belum terhubung ke runtime: yang
  dipakai sehari-hari adalah pengenalan suara HUD browser di atas.

- **Loop observasi belum autopilot.** Rencana yang langkahnya
  gagal/tidak terverifikasi berhenti di situ; SEMAR belum menyusun
  rencana perbaikan sendiri dan belum punya memori preferensi.
  Grounding deskriptif sudah dibangun sebagai resolver
  deterministik atas pohon elemen, tetapi backend aksesibilitas
  nyata belum tersambung sehingga di mesin asli ia gagal jujur,
  bukan menunjuk elemen sungguhan. Benchmark
  bahasa bebas 60 tugas yang dipakai proyek ini tetap 3 lulus
  (keamanan 3, kategori lain 0) sebelum dan sesudah loop ini,
  karena harness-nya mengukur satu kalimat bebas per tugas tanpa
  konteks — loop bekerja pada rencana terstruktur dan percakapan
  berurutan. Angka itu dinyatakan apa adanya, bukan dinaikkan.
- **Undo sempit.** Hanya volume dan fokus aplikasi yang reversibel
  sungguhan; buat berkas, ketik, klik, tutup aplikasi, dan
  tangkap layar tidak bisa dibatalkan lewat `batalkan`. Keadaan
  yang berubah sesudah aksi membuat undo berhenti minta izin atau
  klarifikasi, bukan menimpa diam-diam.
- **Kunci penghubung.** Token lama acak kuat masih diterima demi
  kompatibilitas; bentuk baru `semar_mandor_` + 64 heksadesimal
  yang dianjurkan. Sesudah autentikasi bridge ditolak, jalur
  Mandor gagal tertutup sampai SEMAR dimulai ulang — belum ada
  tombol buka ulang di HUD. Laporan kegagalan ke bridge tersedia
  di protokol tetapi belum dikirim otomatis dari jalur rencana.
- **Windows/macOS belum mesin asli.** Binary Windows hasil
  cross-compile dan jalur macOS belum diverifikasi di mesin
  aslinya; klaim dukungan desktop penuh hanya untuk Linux/X11
  yang teruji.

## Batas tambahan sesudah audit

- "setujui" lewat suara hanya berlaku untuk aksi dari perintah paling akhir.
- Kursor, gulir, fokus, buka aplikasi/pengaturan, atau aksi desktop lain
  mencabut ketik/tekan/klik yang menunggu.
- Linux: ketik/tekan ditolak bila fokus di terminal yang dikenal, atau bila
  fokus tidak bisa dikenali (butuh `xdotool` dan `xprop`). Windows punya
  pengenal jendela foreground sendiri (proses, kelas jendela, kontrol anak
  berfokus, dan tingkat integritas dibaca sebelum SendInput dan dicek ulang
  antar-batch ketikan); terminal/host konsol, shell, peluncur/pencarian
  sistem, dialog Run, HUD, proses sendiri, jendela administrator, dan apa
  pun yang tidak terbaca ditolak. macOS **belum** punya pemeriksaan ini,
  jadi keyboard macOS tetap ditolak.
- Semua combo win/super/cmd dan ctrl+alt, alt+f2, alt+f4, shift+delete ditolak.
- Emulator terminal tidak boleh menjadi aplikasi izin.
- Linux: fokus/tutup mencocokkan WM_CLASS persis dengan nama aplikasi izin.
  Artinya alias harus sama dengan WM_CLASS aplikasi (alias bebas seperti
  `editor` untuk gedit tidak akan ketemu), dan tutup menutup semua
  jendela sekelas itu. WM_CLASS dinyatakan sendiri oleh aplikasi, jadi
  kelas samaran bisa lolos; ini daftar tolak, bukan batas keamanan X11.
- Konfigurasi lama yang memuat terminal sebagai aplikasi izin membuat
  SEMAR menolak start sampai baris itu dihapus.
- `pengaturan` di Linux dijalankan tanpa menunggu: bila aplikasi
  pengaturan langsung gagal sesudah ter-spawn, SEMAR bisa sudah
  melaporkan berhasil.
- Berhenti darurat memutus ketikan/tekanan Linux yang sedang berjalan;
  program bantu desktop lain tetap berbatas 15 detik, jadi berhenti
  tidak selalu seketika di semua jalur.

- Klik tengah ditolak. Ucapan yang diawali "berhenti/stop/setop" selalu
  menghentikan, termasuk aksi desktop Linux yang sedang berjalan.
- Ketik/tekan ditolak bila fokus masih di HUD; HUD menunda 5 detik.

## Tes

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Tes mencakup perilaku dan kasus musuh: traversal, symlink, URL jahat,
string injeksi shell, replay/paralel/kedaluwarsa/substitusi
persetujuan, CSRF host/origin/token, berhenti darurat mencabut
persetujuan, aksi sepele tanpa izin, dan tulis tanpa izin yang tidak
pernah terjadi. Loop observasi diuji terhadap injeksi judul/elemen/
isi berkas/dialog (nol aksi tambahan), taint yang terbawa melewati
persetujuan HUD, anggaran yang habis, retry yang menggandakan
dampak, target elemen yang berganti, receipt yang menyaring
rahasia, undo kedaluwarsa/menimpa, follow-up bersisipan, kunci
lemah/rotasi/pencabutan, dan ringkasan kegagalan yang mencoba
menjadi rencana baru. Keadaan desktop diuji lewat backend pencatat:
resolver elemen (nol/ambigu/nonaktif/tersembunyi/berbahaya),
identitas terikat persetujuan dan pencarian ulang, verifikasi
sukses/gagal/basi, PNG sah/rusak, uraian volume, mesin
tahan-untuk-bicara, sanitasi TTS, dan injeksi nama elemen/judul
jendela.

## Lisensi

Apache-2.0. Lihat berkas `LICENSE`.

## Catatan keamanan

- Keyboard Windows hanya jalan bila pengenal foreground memastikan penerima
  bukan terminal/peluncur/HUD/administrator; klik memeriksa jendela di bawah
  kursor. Explorer (bilah alamat = peluncur) dan IDE berterminal terintegrasi
  ditolak seluruhnya. Lokasi pemasangan dihitung dari akar drive.
- Linux butuh `xdotool`, `xprop`, `xwininfo`. Terminal yang diganti nama dikenali
  dari pty yang dipegang prosesnya (`_NET_WM_PID`). Aplikasi yang pernah
  menjalankan terminal sebagai proses anak ikut ditolak. Klik di desktop
  kosong ditolak.
- Penjaga injeksi gagal tertutup: judul jendela fokus yang gagal
  dibaca, `_NET_WM_PID` yang tidak terbaca/nol (kepemilikan pty
  tidak bisa dibuktikan aman), WM_CLASS yang tidak terbaca, dan
  sesi Wayland (`WAYLAND_DISPLAY`/`XDG_SESSION_TYPE=wayland` —
  jalur X11 hanya melihat jendela XWayland) semuanya menolak
  ketik/tekan/klik, bukan meneruskannya. Judul kosong yang
  terbaca adalah sah. Di Windows judul yang gagal dibaca juga
  ditolak. Klik dinilai dari jendela di bawah penunjuk, bukan
  jendela berfokus: anak jendela di bawah kursor yang alatnya
  gagal dibaca menolak klik (hanya properti WM_CLASS yang memang
  absen yang bukan kegagalan; anak ber-WM_CLASS melewati
  pemeriksaan penuh, anak toolkit tanpa kelas wajib judul dan
  pid terbaca tidak memegang pty), dan klik berkoordinat yang
  ditolak pemeriksa di tujuan (atau pemindahan yang gagal)
  memulihkan posisi kursor lama.
- Berkas token (`--token-file`, `--mandor-token-file`) wajib
  berkas biasa, bukan symlink/hardlink/FIFO, maksimum 4096 byte:
  di Unix berizin tidak lebih terbuka dari 0600; di Windows
  dibuka tanpa mengikuti reparse point, hardlink ditolak pada
  handle yang terbuka, dan ACL berkas adalah tanggung jawab
  pemilik (SEMAR tidak memeriksa/mengatur ACL Windows).
  `--token` di baris perintah dihapus dan ditolak tanpa
  memantulkan nilainya. Alternatifnya variabel lingkungan
  `SEMAR_TOKEN` / `SEMAR_MANDOR_TOKEN`.
- Residu: terminal/konsol di dalam halaman web, bilah alamat browser (ketikan
  yang disetujui bisa membuka URL lokal), DNS rebinding, terminal yang tidak
  menyatakan `_NET_WM_PID` palsu dengan kelas samaran, celah batch
  ketikan (sampai 16 unit) saat fokus pindah di antara pemeriksaan
  dan pengiriman input, dan jalur Windows yang belum pernah
  dijalankan di Windows asli. Folder tulis-pengguna Windows
  (`AppData\Local\Programs`, `WindowsApps`) hanya dipercaya di
  dalam profil pengguna saat ini (`USERPROFILE`); profil pengguna
  lain, atau profil yang tidak bisa ditentukan, tidak dipercaya.
- **Target ketik/tekan/klik tidak terikat identitas jendela saat
  persetujuan.** Yang disetujui adalah teks/combo/koordinat persis;
  sebelum dispatch hanya diperiksa penerima bukan terminal/HUD/
  peluncur. Popup atau aplikasi lain yang mencuri fokus sesudah
  persetujuan (termasuk jeda 5 detik HUD) bisa menerima ketikan/
  klik itu. Jalur elemen terikat identitas; jalur desktop biasa
  belum.
- **Redirect URL tidak terkendali.** `buka https://...` memvalidasi
  URL awal dan resolusi DNS-nya, tetapi browser bebas mengikuti
  redirect/meta-refresh/JS ke alamat lokal sesudahnya. Tujuan akhir
  tidak ditampilkan ke Bos; jangan setujui URL yang tidak dikenal.
- **Relay bridge lokal.** Autentikasi HMAC dua arah membuktikan
  pihak di jalur memegang token dan menjaga integritas rencana,
  tetapi tidak mengenkripsi: proses lokal yang merebut port bridge
  lalu meneruskan handshake ke bridge asli bisa membaca tujuan dan
  rencana (tidak bisa mengubahnya). Proses setingkat user yang sama
  pada dasarnya di luar batas perlindungan SEMAR.
- `tutup <aplikasi>` di Linux butuh `wmctrl` (meminta tutup, bukan menghancurkan jendela).
- `alt+f1`, `alt+space`, `ctrl+esc`, `ctrl+shift+esc`, dan
  `shift+esc` (pengelola tugas browser) selalu ditolak. Begitu
  juga tempel clipboard (`ctrl+v`, `ctrl+shift+v`, sama seperti
  klik tengah), DevTools/konsol (`f12`, `ctrl+shift+i/j/c/k/p/e/m/s/z`,
  `shift+f5/f7/f9`), menu konteks (`f10`), dan pindah jendela
  (`alt+tab`, `alt+esc`): isinya tidak terlihat di layar persetujuan
  atau menggerus konteks aksi persis yang disetujui. Redo tetap bisa
  lewat `ctrl+y`, yang berisiko dan wajib persetujuan seperti biasa;
  begitu juga `esc` polos, pindah tab (`ctrl+tab`), dan bilah
  alamat (`alt+d`) tidak diblokir.
- Aplikasi daftar izin di-pin identitasnya (path kanonik, ukuran,
  waktu ubah, hash isi) saat SEMAR start. Aplikasi yang belum ada
  saat start, atau yang isinya berubah (termasuk update sah),
  ditolak dibuka sampai SEMAR di-restart. Berkas aplikasi di atas
  256 MiB tidak di-hash; hanya tuple identitasnya yang dibandingkan.
  `flatpak`/`snap` hanya boleh argumen tetap `run <app-id>` polos.
- URL publik wajib terbukti publik: resolusi DNS yang gagal, kosong,
  atau melewati batas waktu membuat URL ditolak (fail-closed).
  Akibatnya lingkungan proxy/DoH yang resolver lokalnya gagal tidak
  bisa membuka URL lewat SEMAR.
- Audit tidak mencatat nama berkas maupun karakter tombol tunggal.
