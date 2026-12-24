# SEMAR

SEMAR adalah asisten kontrol komputer lokal yang dinamai dari tokoh
punakawan dalam wayang Jawa: penasihat yang tenang, yang menjaga
tuannya dari keputusan gegabah. Fase 1 adalah inti amannya.

Prinsipnya satu: **izin hanya untuk aksi berisiko.** Hal sepele langsung
jalan tanpa izin, supaya memakai SEMAR tidak terasa seperti mengisi
formulir. Aksi yang mengubah sesuatu wajib disetujui secara eksplisit,
sekali pakai, sesudah aksi persisnya ditampilkan. Sisanya ditolak.

SEMAR bukan autopilot. Ia tidak menebak maksud, tidak menjalankan
perintah bebas, dan tidak mengambil keputusan sendiri.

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
5. `semar say <teks>` membacakan teks lewat TTS sistem (espeak-ng
   suara `id` di Linux, SAPI di Windows, `say` di macOS);
   `semar voice-check` melaporkan kesiapan suara di mesin ini.

**Suara Bos mutlak.** Aksi berisiko yang diucapkan Bos langsung
dijalankan tanpa klik, dan kata "ya/setujui/oke jalankan" lewat
suara menyetujui aksi berisiko terbaru yang menunggu persetujuan
(misalnya yang diminta lewat teks). Klik di HUD tetap tersedia.
Yang selalu ditolak tetap ditolak dari suara juga: shell bebas,
hapus, kata sandi/login, uang, dan URL lokal/privat. Catatan jujur:
SEMAR belum bisa membedakan suara Bos dari suara orang lain, TV,
atau rekaman di ruangan yang sama — siapa pun yang terdengar
mikrofon bisa memerintah. Mode "Dengar terus" karena itu mati
secara bawaan; nyalakan hanya bila ruangan terkendali.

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
- `volume naik|turun|bisu`
- `pengaturan [umum|wifi|bluetooth|suara|tampilan|baterai|privasi]`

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

Selalu ditolak (BLOCK):

- Shell bebas dan perintah tak dikenal, dalam bentuk apa pun.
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

## Cara pakai

Butuh Rust (cargo). Tidak ada dependensi eksternal.

```sh
cargo build --release

# Jalankan HUD lokal. Folder sandbox dibuat bila belum ada.
./target/release/semar serve --sandbox ~/semar-sandbox \
    --allow-app firefox=/usr/bin/firefox

# Bukti ujung-ke-ujung tanpa membuka apa pun di mesin:
./target/release/semar demo

# Klasifikasi saja, tidak menjalankan apa pun.
# Kode keluar: 0 sepele, 2 berisiko, 3 block.
./target/release/semar check buat file catatan.txt halo

# SEMAR membacakan teks lewat TTS sistem / cek kesiapan suara:
./target/release/semar say "Halo Bos, saya Semar."
./target/release/semar voice-check

# Kendali HUD yang sedang berjalan (port + token dari keluaran serve):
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

## Sandbox dan audit

Semua baca/tulis berkas hanya di satu folder sandbox. Path harus
relatif, tanpa `..`, tanpa komponen symlink, dan hasil kanoniknya harus
tetap di dalam sandbox. Batas ukuran: perintah 4 KiB, isi tulis
16 KiB, baca 64 KiB, daftar 200 entri.

Setiap kejadian dicatat terstruktur (waktu, kejadian, detail aman) ke
`.semar-audit.log` di dalam sandbox. Audit tidak pernah memuat isi
berkas, teks notifikasi, query URL, token sesi, atau hash persetujuan.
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
  path biasa masih punya celah tukar yang sangat sempit. Jangan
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
- **Bukan autopilot.** SEMAR tidak memahami bahasa bebas di luar
  bentuk perintah di atas dan tidak punya perintah shell, hapus,
  kata sandi, atau uang. Tetapi ketik/tekan/klik yang disetujui di
  aplikasi GUI tetap bisa berdampak seperti tangan sendiri —
  menghapus, mengisi sandi, atau membayar — jadi persetujuan aksi
  persis adalah gerbangnya, bukan jaminan hasil.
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
  nama aplikasi daftar izin. macOS: keyboard/volume/pengaturan
  lewat osascript, mouse belum tersedia. Jalur desktop Windows dan
  macOS belum teruji di mesin aslinya.
- Sumber acak token/nonce memakai sumber acak sistem operasi
  (`/dev/urandom`, atau BCryptGenRandom di Windows) dan berhenti
  bila tidak tersedia; tidak ada cadangan yang bisa ditebak.

## Batasan keamanan tambahan

- "setujui" lewat suara hanya berlaku untuk aksi dari perintah paling akhir.
- Kursor, gulir, fokus, buka aplikasi/pengaturan, atau aksi desktop lain
  mencabut ketik/tekan/klik yang menunggu.
- Linux: ketik/tekan ditolak bila fokus di terminal yang dikenal, atau bila
  fokus tidak bisa dikenali (butuh `xdotool` dan `xprop`). Windows/macOS
  **belum** punya pemeriksaan ini.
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
pernah terjadi.

## Lisensi

Apache-2.0. Lihat berkas `LICENSE`.
