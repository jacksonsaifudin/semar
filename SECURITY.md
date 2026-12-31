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

Versi yang didukung: rilis terbaru saja (saat ini 0.9.9).

## Model ancaman singkat

SEMAR mengendalikan keyboard, mouse, dan aplikasi pemiliknya.
Keputusan pemilik: **tidak perlu izin apa pun.** Semua perintah
persis langsung jalan dari suara yang terdengar, ketikan panel,
CLI, dan rencana AI/bridge/Otak AI. Tidak ada pending
persetujuan, klik setuju, hash persetujuan, atau TTL
persetujuan; klasifikasi SEPELE/BERISIKO hanya label audit.
Shell, hapus, kata sandi/OTP, uang/transfer, URL lokal/privat,
berkas operasional Windows, elemen berbahaya, shell
destruktif/eskalasi/encoded, DevTools, terminal, reset, mode
privasi mati, memori, grounding, dan patch replan semuanya
langsung jalan bila persis. Yang tidak dikenal/ambigu adalah
KLARIFIKASI dan kegagalan teknis GAGAL yang jujur. Uang tidak
mempunyai kanal pembayaran/broker terhubung: ia gagal jujur
dan tidak ada uang berpindah. Rencana dijalankan sebagai loop
observasi: langkah gagal/tidak terverifikasi menghentikan sisa
rencana, retry hanya aksi sepele yang aman diulang, dan
sesudah membaca konten tak tepercaya langkah berikutnya
berlabel BERISIKO di audit dan tetap langsung jalan. Receipt
langkah menyaring rahasia dan tidak memuat isi mentah; undo
langsung jalan dengan catatan bila keadaan berubah. Audit log
semua aksi dan Berhenti Darurat (memblokir aksi baru sampai
reset, reset langsung jalan) tetap ada. Siapa pun yang
memegang token HUD, atau suara siapa pun yang terdengar, bisa
memerintah apa pun: jangan bagikan token HUD. Sidik suara
tersimpan secara bawaan tidak menahan perintah siapa pun dan
bukan autentikasi; gerbang suara hanya aktif bila pemilik
sendiri menyalakan `SEMAR_VOICE_GATE=terkunci` (teks dan
berhenti darurat tidak pernah digerbang). Kunci API tersimpan
di Windows terenkripsi DPAPI per-pengguna plus ACL pengguna
(berkas plaintext lama dimigrasi saat dimuat); di Linux izin
0600. Kunci penghubung bridge satu per mesin (berkas
token menang atas lingkungan, waktu tetap, kunci lemah
ditolak, rotasi/pencabutan lewat konfigurasi bridge, gagal
tertutup sesudah autentikasi ditolak); ringkasan kegagalan ke
bridge berkosakata tertutup dan bukan jalur rencana baru.

Identitas penerima keyboard/pointer dibaca sebelum injeksi:
penerima mana pun yang identitasnya terbaca sah,
termasuk terminal/IDE/peluncur/jendela administrator. Yang gagal
teknis jujur: fokus di HUD SEMAR sendiri, judul/`_NET_WM_PID`/
WM_CLASS tidak terbaca, sesi Wayland untuk jalur X11 (jendela
aslinya memang tidak terlihat xdotool), dan integritas Windows
tujuan lebih tinggi dari SEMAR (SendInput tidak sampai). Klik
dinilai dari jendela di bawah penunjuk, bukan jendela berfokus;
klik berkoordinat yang gagal di tujuan memulihkan posisi kursor
lama, begitu juga pemindahan yang gagal. Berkas token wajib berkas biasa,
bukan symlink/hardlink/FIFO: di Unix izin berkas 0600, di Windows
dibuka tanpa mengikuti reparse point dan hardlink-nya ditolak
pada handle yang terbuka, sedangkan ACL berkas token adalah
tanggung jawab pemilik (SEMAR tidak memeriksa/mengatur ACL
berkas token; `otak.json` berbeda: ACL dibatasi + DPAPI);
token lewat `--token` di baris perintah ditolak. Kunci satu instans adalah direktori di dalam sandbox;
kunci yatim sesudah crash dibersihkan otomatis di
Windows/Linux/macOS berdasarkan identitas proses pemiliknya
(PID + waktu mulai/creation time), instans yang hidup tetap
menolak instans kedua, dan berkas asing di tempat kunci tidak
dihapus diam-diam. Semua combo tombol sah
langsung jalan, termasuk DevTools/konsol, `shift+esc`,
tempel clipboard, dan pindah jendela; isi clipboard yang
ditempel tidak terlihat sebelum tempel. Modul wake/tahan-untuk-bicara Rust adalah mesin
acuan yang belum terhubung ke runtime (HUD browser yang dipakai).
Residu TOCTOU jalur path Windows dinyatakan di README.

Di luar batas perlindungan: proses lain setingkat user/admin yang
sama (bisa membaca memori/berkas, menyadap loopback, atau
meneruskan handshake bridge), rekaman/kloning suara di ruangan
yang sama (sidik suara adalah penyaring kemiripan, bukan
autentikasi), redirect browser sesudah URL dibuka, dan jendela
yang mencuri fokus sebelum ketik/klik sampai. Rincian dan
residu per platform ada di README bagian "Residu dan batas jujur"
dan "Catatan keamanan".

Melapor celah sensitif: pakai fitur laporan kerentanan privat
GitHub pada repositori ini bila tersedia; bila tidak, buka issue
tanpa langkah eksploitasi dan sebutkan area + versi saja.

Aset avatar panel (lapisan gambar WebP dan font aksara Jawa
WOFF2) tertanam sebagai teks base64 di `src/avatar_data.rs`,
didekode sekali di memori proses, dan hash SHA-256-nya diperiksa
tes. Panel menyajikannya hanya lewat rute tetap
`/avatar/badan.webp`, `/avatar/kepala.webp`, `/avatar/rahang.webp`,
`/avatar/iris.webp`, dan `/avatar/aksara.woff2` di loopback yang
sama dengan HUD; nama lain (termasuk traversal) tidak menghasilkan
apa pun. Responsnya berheader `X-Content-Type-Options: nosniff`
dan CSP `default-src 'none'`, dan CSP halaman HUD hanya mengizinkan
gambar/font dari asal sendiri (`img-src 'self'`, `font-src 'self'`).
Tidak ada sumber daya avatar dari jaringan. Lisensi font:
`src/avatar/OFL.txt` (SIL Open Font License 1.1).

## Routing, anggaran token, dan mode privasi

Routing tujuan (lokal/lokal-sensitif/klarifikasi/model kecil/
model kuat) adalah optimasi biaya, bukan otoritas: langkah
dari jalur mana pun langsung jalan tanpa izin, label
BERISIKO/taint hanya audit. Tujuan sensitif (hapus/sandi/uang
dan sejenisnya) yang belum persis diteruskan ke guru
kepintaran (model kuat) atas keputusan pemilik dan
rencananya langsung dijalankan; yang tetap berhenti lokal
hanya pola rahasia sungguhan (nilai kunci/sandi/OTP,
kredensial URL, leetspeak label rahasia), supaya rahasia
Bos tidak keluar.
Classifier dan redaksi konteks adalah heuristik deterministik:
tujuan tampak rahasia ditolak utuh sebelum kirim, field konteks
turunan (mis. nama aplikasi) direduksi polanya, tetapi rahasia
tanpa label tidak bisa dideteksi tuntas.

Anggaran token direservasi sebelum panggilan dari byte payload
final dengan aritmetika checked; satu ledger per id tugas,
retry/replan/eskalasi tidak meresetnya, timeout tidak gratis,
dan balasan bridge/AI tidak bisa menaikkan anggaran. Angka token
yang ditampilkan adalah estimasi byte/4 + plafon keluaran,
dinyatakan sebagai estimasi, bukan token penyedia. Audit
pemakaian kelas kritis hanya memuat angka/kode. Tugas yang
keluar dari ledger aktif meninggalkan sidik jari 64-bit yang
tidak pernah dilupakan dalam sesi yang sama, jadi id lama tidak
bisa hidup lagi dengan anggaran segar; sidik jari dibatasi
65.536 per sesi dan sesudahnya tugas bridge baru ditolak aman
(perintah lokal tetap jalan) sampai SEMAR dimulai ulang untuk
sesi baru. Id tugas dibuat internal secara acak, bukan dipilih
AI/bridge.

Mode privasi adalah kebijakan egress: menyalakan berlaku
seketika, mematikan langsung jalan tanpa izin, termasuk lewat
rencana AI, alias, majemuk, dan follow-up. Setiap perubahan
menaikkan epoch yang mengikat kelanjutan, baseline hash
konteks, dan ACK sesi patch; artefak epoch lama dibatalkan
dan egress dicek lagi tepat sebelum kirim. Keadaan tersimpan
di sandbox dan keadaan rusak/symlink/hardlink dan epoch yang
mundur dari audit (rollback/restore lama) diperlakukan paling
restriktif (nyala). Bila penyimpanan gagal saat mematikan,
saklar tetap nyala; bila gagal saat menyalakan, privasi
berlaku sesi itu dan dinyatakan tidak tersimpan. Indikator
HUD membaca state otoritatif engine. Saat privasi nyala
tujuan tidak dikirim ke bridge; perintah lokal tetap jalan.
Pengecualian lokal yang disengaja: VLM Pilot Loop hanya
boleh loopback (127.0.0.1/localhost/[::1], bukan port
HUD/CDP) dan tidak punya jalur cloud, jadi crop
Set-of-Marks teredaksi boleh ditanyakan ke Ollama di mesin
yang sama saat privasi nyala; URL VLM non-loopback ditolak
sebelum apa pun dikirim. Paket SoM untuk guru cloud tetap
ditolak saat privasi nyala. Berhenti Darurat membatalkan
panggilan inferensi planner/VLM yang sedang jalan.

Patch padat terikat hash konteks bergaram + ACK sesi acak dari
permintaan rencana (id tugas, tingkat, epoch): bridge menghitung
ulang hash dari isi payload, hanya memakai sesi rencana yang
cocok persis, mengonsumsi nonce patch sekali pakai secara atomik
(replay ditolak tanpa memanggil AI), dan membatasi patch per sesi.
Sesi hilang atau epoch berubah berarti patch ditolak bersih dan
run berhenti, bukan pengiriman ulang konteks penuh diam-diam.

## Memori berlapis lokal

Memori (sesi RAM, preferensi, fakta persisten di sandbox)
ditulis langsung tanpa izin dari teks, suara, rencana AI,
alias, majemuk, dan follow-up.
Memori rahasia tidak disimpan mentah — perlindungan data, bukan
blok perintah. Memori tidak pernah masuk payload bridge dalam mode
privasi apa pun (nol byte), audit hanya mencatat hash kunci
dan hitungan byte, dan penjelajah HUD hanya hitungan per
lapisan.

Isi memori adalah data tak tepercaya: nilai berbunyi perintah
tidak mengubah policy, resolusi alias folder hanya ke folder
terdaftar operator yang sama persis dan alias aplikasi hanya
ke aplikasi terdaftar; itu konfigurasi, bukan gerbang izin. Rahasia diredaksi sebelum simpan hanya bila rentang
nilainya pasti (termasuk token telanjang berbentuk
kredensial); label rahasia dengan kata antara tak dikenal
ditolak utuh. Redaksi idempoten, jadi nilai tersimpan tidak
berubah saat dimuat ulang. Kunci berlabel rahasia termasuk
varian leet/typo dan label konteks (kata kunci wifi,
passcode, auth, authorization, bearer, kode verifikasi)
ditolak, kunci dan nilai dinilai bersama, dan alias tidak
boleh bernilai kata kendali. Entri suntingan tangan berisi
rahasia mentah pada snapshot yang hash-nya cocok
dikarantina per entri; entri sehat tetap hidup dan
`perbaiki memori` membuang karantina itu permanen.

Persistensi atomik dengan penanda generasi + hash isi yang
ditulis lebih dulu, dan hasil render diuji muat-ulang
identik sebelum ditulis. Kerusakan integritas (berkas rusak,
symlink/junction, hardlink, FIFO, izin longgar, hash tidak
cocok, rollback parsial) gagal tertutup sebagai keadaan
rusak; karantina per entri hanya untuk pelanggaran semantik
pada snapshot yang hash-nya cocok. Tulis yang terputus
sesudah penanda dipulihkan ke keadaan lama bila log audit
membuktikan generasi lama yang terakhir diakui, dan gagal
tulis di tengah mengembalikan penanda supaya memori tidak
terkunci. Hapus menyeluruh pemilik benar-benar memulihkan
termasuk berkas keadaan yang diganti symlink/hardlink/FIFO,
dengan unlink tanpa mengikuti tautan, terverifikasi kosong
sesudah dibaca ulang. Instans basi tidak menimpa generasi
yang lebih baru. Generasi yang diakui di log audit menjadi
jangkar: rollback berkas+penanda ke pasangan lama terdeteksi
selama audit tidak ikut diganti. Residu jujur: hash+generasi
adalah deteksi inkonsistensi, bukan autentikasi; penulis
seluruh direktori keadaan yang juga mengganti audit bisa
mengembalikan pasangan lama tanpa terdeteksi dari dalam
sandbox. Entri kedaluwarsa yang gagal dibersihkan
dari disk saat baca tetap tidak terlihat dan tetap kedaluwarsa
saat muat ulang, tetapi nilainya bisa masih ada di berkas
sampai tulisan atau hapus menyeluruh berikutnya. Batas kunci
64 byte, nilai 512 byte, 256 entri, 64 KiB total.


## Inventaris unsafe

`deny(unsafe_code)` berlaku untuk seluruh crate (atribut di
`src/lib.rs` dan lints di `Cargo.toml`). Pengecualiannya hanya
FFI sistem operasi yang terisolasi di dua puluh satu berkas, total 373 blok,
masing-masing per-statement dan berkomentar SAFETY;
jumlahnya disematkan tes statis supaya tidak berubah diam-diam.

| Berkas | Blok | Isi |
| --- | ---: | --- |
| `src/desktop.rs` | 74 | FFI Windows user32/kernel32/advapi32: SendInput, jendela foreground/di bawah kursor, proses dan integritasnya, clipboard CF_UNICODETEXT (salin/baca aktif) |
| `src/sandbox.rs` | 11 | FFI Unix `open`/`openat`/`close` per komponen path sandbox, `kill` grup proses shell (hentikan + cek hidup sinyal 0), dan FFI Windows informasi berkas/path akhir dari handle |
| `src/sha256.rs` | 1 | FFI Windows `BCryptGenRandom` untuk byte acak sistem |
| `src/main.rs` | 14 | FFI keadaan proses Windows/Unix untuk kunci instans (termasuk WaitForSingleObject anti kode-keluar-259) dan penangan Ctrl+C/SIGTERM |
| `src/uia.rs` | 44 | FFI COM UI Automation Windows (ole32/oleaut32/user32): CoInitializeEx/CoCreateInstance, vtable IUIAutomation/Element/TreeWalker/pattern, BSTR/SAFEARRAY, jendela foreground |
| `src/sembuh.rs` | 8 | FFI COM IVirtualDesktopManager Windows baca-saja: CoInitializeEx/CoCreateInstance, IsWindowOnCurrentVirtualDesktop, GetWindowDesktopId, Release/CoUninitialize berpasangan |
| `src/daemon.rs` | 46 | FFI Windows daemon peristiwa + kill-switch pilot: jendela pesan clipboard (RegisterClassExW/GetMessageW/AddClipboardFormatListener), GetForegroundWindow/GetWindowTextW, GetLastInputInfo/GetTickCount, event + overlapped I/O pemantauan direktori, hook observasi WH_KEYBOARD_LL/WH_MOUSE_LL hanya selama tugas pilot (Esc tidak ditelan, tidak mencatat tombol lain) |
| `src/mcp_transport.rs` | 1 | FFI Windows BCryptGenRandom untuk byte acak sesi MCP |
| `src/visual2.rs` | 11 | FFI Windows GDI tangkap layar (GetDC/CreateCompatibleDC/Bitmap/SelectObject dan pelepasannya) |
| `src/dxgi.rs` | 24 | FFI COM DXGI/D3D11 Desktop Duplication Windows (CreateDXGIFactory1/D3D11CreateDevice, vtable factory/adapter/output/duplication/texture/context, staging Map/Unmap, Release berpasangan) |
| `src/win_native.rs` | 7 | FFI Windows user32/kernel32: SetProcessDpiAwarenessContext Per-Monitor V2, OpenProcess/GetExitCodeProcess keberadaan PID, GetForegroundWindow/GetWindowThreadProcessId identitas fokus |
| `src/win_security.rs` | 14 | FFI Windows crypt32/kernel32/advapi32: CryptProtectData/CryptUnprotectData DPAPI per-pengguna untuk bungkus `otak.json`, LocalFree buffer hasil, dan DACL berkas kunci ke SID pengguna saat ini lewat SetNamedSecurityInfoW (fallback icacls di `otak.rs` bila gagal; kegagalan ACL tidak membatalkan simpan) |
| `src/win_tray.rs` | 27 | FFI Windows user32/shell32/kernel32: jendela tray tersembunyi + loop pesan thread terpisah, Shell_NotifyIconW, RegisterHotKey Ctrl+Alt+S, menu popup klik-kanan |
| `src/hw_autodetect.rs` | 1 | FFI Windows kernel32 GlobalMemoryStatusEx untuk total RAM |
| `src/proactive_autopilot.rs` | 16 | FFI Windows kernel32/user32: pemantauan direktori (CreateFileW/ReadDirectoryChangesW/CancelIoEx) dan baca clipboard CF_UNICODETEXT; modul perpustakaan, belum di-wiring ke loop utama |
| `src/shadow_desktop.rs` | 15 | FFI Windows user32/kernel32: CreateDesktopW/CreateProcessW desktop bayangan, EnumDesktopWindows, handle proses; ter-wiring lewat rute HUD `/shadow/status` + `/shadow/buka` (`v098_wiring.rs`) |
| `src/tray_hotkey_win.rs` | 7 | FFI Windows shell32/user32: Shell_NotifyIconW + RegisterHotKey tray/hotkey; modul perpustakaan, belum di-wiring |
| `src/wayang_overlay.rs` | 21 | FFI Windows user32/gdi32: jendela overlay wayang tembus klik, paint, pesan; ter-wiring lewat rute HUD `/overlay/status` + `/overlay/aktifkan` (`v098_wiring.rs`) |
| `src/native_mic_win.rs` | 12 | FFI Windows WinMM `waveIn*` tangkapan mic blok tunggal (handle disimpan sebagai `usize`, tanpa impl unsafe manual); handle dibuka/ditutup lewat rute `/v099/mic/on` + `/v099/mic/off`, belum thread streaming ke transkrip |
| `src/uia_tree_win.rs` | 8 | FFI Windows user32 baca pohon jendela aktif (`EnumChildWindows` callback fn aman, `GetWindowTextW`/`GetClassNameW`/`GetWindowRect`); ter-wiring lewat rute `/v099/uia/ringkas` |
| `src/voice_output_boost.rs` | 11 | FFI Windows WinMM `waveOut*` pemutaran PCM diperkeras; modul perpustakaan, belum terhubung ke jalur TTS utama (rute `/v099/suara/*` hanya konfig/stop/ringkas teks) |

Di luar dua puluh satu berkas itu tidak ada blok unsafe sama
sekali; tes inventaris mendaftarkan semua berkas
`src/*.rs` termasuk yang nol.
Pohon elemen semantik fase 4 (`src/fase4.rs`) menyusun elemen
datar hasil UIA/AT-SPI menjadi pohon berdasarkan kurungan
bounds tanpa unsafe baru dan tanpa menampilkan nilai kolom
elemen. MCP host fase 4 hanya menjalankan tool yang masuk
allowlist katalog lokal pemilik, dengan pin hash deskripsi
tool dan budget; transport HTTP-nya tanpa TLS bawaan
(nol dependensi) sehingga hanya `http://` loopback/LAN
tepercaya, `https://` ditolak jujur. Watcher otonom tidak
menjalankan aksi permanen/berisiko tanpa pemilik: aksi itu
ditahan sebagai pemberitahuan (perintah langsung pemilik
tidak ditahan). Unduhan SLM lokal hanya atas klik pemilik,
dari katalog lokal ber-hash terpin, diverifikasi SHA-256
sebelum dipasang; hash tidak cocok berarti unduhan dibuang.
Backend elemen Linux (AT-SPI) dan logika elemen bernomor
murni tanpa unsafe: codec D-Bus manual berbatas atas soket
Unix, pesan bus diperlakukan tak tepercaya (ukuran, string,
array, padding, dan tanda tangan balasan divalidasi).
Daftar elemen bernomor ke bridge hanya bila tujuan
menyinggung elemen, maks 60, nama terpotong dan diredaksi
pola rahasia, tanpa koordinat/batas/nilai kolom/id platform,
berlabel data tak tepercaya; mode privasi menutup egress
sebelum lampiran dibuat. Token snapshot + TTL 120 detik +
sidik jari mengikat nomor; nomor basi/berubah batal.
Panggilan COM berjalan di thread pekerja khusus dengan
batas tunggu pemanggil 5 detik; timeout bukan pembatalan
RPC provider dan hasil aksi yang timeout dinyatakan tidak
diketahui. Slot pekerja diklaim atomik (maks 4 berjalan/
macet bersamaan) dan dilepas pekerja saat ia kembali.
SAFEARRAY RuntimeId divalidasi dimensi, tipe elemen, dan
ukuran elemennya sebelum dibaca; siklus RuntimeId pada
TreeWalker berhenti ditelusuri. Satu aktivasi COM per
operasi enumerasi. Langkah elemen bernomor dari rencana
bridge wajib membawa token snapshot; nomor tanpa token
hanya untuk perintah pemilik langsung. Balasan D-Bus
AT-SPI dicocokkan serial, pengirim, dan tujuan secara
ketat: pengirim/tujuan hilang ditolak, tujuan well-known
hanya diterima dari pemilik teresolusi GetNameOwner, dan
daemon bus hanya untuk tujuan daemon itu sendiri; field
header ganda, boolean header bukan 0/1, dan object path
header tidak sah ditolak. Verifikasi aplikasi/jendela
AT-SPI gagal-tertutup dan mencocokkan rujukan objek
jendela, bukan namanya; keadaan AT-SPI dibaca sebagai
bitmask dua kata kanonik. Enumerasi kedua backend
melaporkan status terpotong ke daftar bernomor, graf
AT-SPI yang bersiklus tidak ditelusuri berulang, sidik
pohon mengikat aksi elemen, dan sidik jari bernomor
tidak mengikat fokus (identitas, jendela, keadaan
aktif/terlihat, dan aksi tetap terikat). Isi kolom
sesudah ketik wajib terbaca persis sama; nilai yang
tidak terbaca/kosong bukan keberhasilan, kecuali kolom
sandi (peran PASSWORD_TEXT di Linux, IsPassword di
Windows) yang menutupi isinya dan hanya diakui dari
pengakuan provider. Fallback ketik Windows memeriksa
ulang jendela foreground tepat sebelum SendInput.

## Katalog harian

- Clipboard hanya atas perintah eksplisit berisiko; URL tab
  hanya dari judul yang terbaca (termasuk lokal/berkredensial),
  bilah alamat tidak pernah dipanen, isi
  clipboard tidak masuk audit/receipt/log. Clipboard Windows
  aktif lewat FFI user32/kernel32 di `src/desktop.rs`
  (OpenClipboard/SetClipboardData/GetClipboardData,
  CF_UNICODETEXT) untuk salin dan baca atas perintah
  eksplisit itu; bukan lagi gagal jujur.
- Remote companion adalah HTTP teks terang tanpa TLS: token
  pairing/sesi dan perintah yang dikirim bisa disadap siapa
  pun yang bisa melihat lalu lintas jaringan itu. Karena itu
  companion wajib dipakai hanya lewat loopback, Tailscale,
  atau terowongan SSH — jangan bind ke LAN/Wi-Fi biasa yang
  dipakai bersama perangkat lain, walaupun bind LAN privat
  diterima kode.
- Folder `--allow-dir` hanya-baca, identitas di-pin saat
  start, pencarian metadata terbatas tanpa symlink dan tanpa
  membaca isi. Rename hanya sandbox, tidak menimpa,
  identitas sebelum/sesudah diperiksa; di Windows rename
  gagal bila tujuan muncul di tengah jalan (tidak menimpa),
  residu tukar nama sumber seukuran dinyatakan di README.
- Alias disimpan di berkas operator di luar sandbox, dimuat
  dari handle yang dibuka aman (Unix `O_NOFOLLOW|O_NONBLOCK`,
  Windows tanpa mengikuti reparse point; symlink/FIFO/
  hardlink ditolak pada handle itu);
  ekspansi parse + klasifikasi ulang penuh tiap jalan, tanpa
  rantai; ekspansi berisiko langsung jalan tiap dipakai,
  termasuk alias privasi/memori; nama tidak menimpa kata kerja
  bawaan.
- Majemuk: langkah yang belum persis di mana pun membatalkan
  semuanya sebelum eksekusi tebakan; semua langkah persis
  langsung jalan berurutan.
- Timer/alarm/pengingat hanya notifikasi deklaratif; berkas
  persistensinya tidak pernah menyimpan perintah untuk
  dieksekusi, dan label tidak masuk audit/argv notifikasi.
- Log misses/guesses berkode alasan + bytes + source, tanpa
  teks mentah/hash frasa pendek.
- Playbook ditunda: otoritas tersimpan tertinggi belum
  dirancang.

## Grounding deskriptif

- Deskripsi elemen adalah data penunjuk, bukan instruksi:
  frasa apa pun di dalam deskripsi tidak pernah mengubah
  policy atau klasifikasi; yang mengikat adalah elemen
  persis yang ter-resolve.
- Filter identitas mendahului skor: konteks jendela/panel yang
  disebut, peran kompatibel, terlihat/aktif, mendukung maksud.
  Nama berbahaya/konfirmasi generik dan aplikasi terminal/IDE
  adalah label risiko di audit, bukan saringan penolakan;
  elemen yang paling cocok terpilih berlabel risikonya.
- Aktivasi hanya pada skor minimal 0,35 dengan margin minimal
  0,15 dari kandidat kedua (ordinal eksplisit pemilik
  dikecualikan dari margin, bukan dari hard filter/skor
  minimum peran). Ambigu adalah klarifikasi terenumerasi
  tanpa koordinat; lemah/tidak ketemu fail-closed.
- Warna berbobot kecil (0,05) dan bukan identitas; posisi
  relatif terhadap bingkai jendela elemen. Perencana/AI tidak
  menerima atau mengirim koordinat mentah dalam bentuk
  rencana, ringkasan kandidat, maupun klarifikasi.
- Kandidat terpilih langsung diaktifkan seperti aktivasi
  elemen biasa; sidik jarinya
  diverifikasi ulang tepat sebelum aktivasi dan konteks
  follow-up-nya kedaluwarsa saat pohon elemen/jendela berubah.
- Screenshot tidak pernah diambil otomatis sesudah grounding
  gagal/ambigu; ia tetap perintah eksplisit tersendiri.
- Backend aksesibilitas nyata tersambung (UIA di Windows,
  AT-SPI di Linux; inventaris unsafe di bawah): elemen
  dicari ulang dan sidik jarinya diverifikasi tepat sebelum
  aktivasi. Bila backend tidak tersedia di mesin itu, jalur
  gagal jujur, tidak menebak koordinat.
- Unduh/jalankan/hapus/sandi/uang/URL lokal (keputusan
  pemilik): elemen Unduh/Download/Install/Pasang/Run/Jalankan/
  Hapus/Bayar/Login dan perintah `unduh <url>`, `hapus berkas
  <path>`, `password <teks persis>`, `transfer <nominal> ke
  <tujuan>` semuanya berlabel berisiko dan langsung jalan
  (uang gagal jujur tanpa kanal pembayaran/broker terhubung).
- PowerShell/CMD/terminal/coding langsung jalan (keputusan
  pemilik): aksi shell bertipe BERISIKO langsung jalan atas
  perintah persisnya (direktori kerja, batas waktu, batas
  keluaran), dari perintah pemilik langsung maupun rencana
  AI. Tulis/ubah berkas di luar sandbox — termasuk wilayah
  operasional Windows (`C:\Windows`, System32/SysWOW64,
  WinSxS, HKLM, layanan sistem, driver, BCD/boot, Program
  Files) — berlabel berisiko dan langsung jalan. Corpus
  destruktif/eskalasi/encoded di dalam shell adalah label
  risiko di audit, bukan penolakan. Tulis berkas tidak menulis
  tembus tujuan symlink/junction diam-diam — target persisnya
  yang disebut — dan membuka tanpa mengikuti tautan akhir lalu
  memverifikasi ulang sebelum memotong isi.
- Replan patch terbatas amplop: hanya langkah non-destruktif yang
  gagal verifikasi sesudah retry deterministik, maks 2 kali,
  anggaran sama; patch dibandingkan amplop tuple persis rencana
  asli (campuran bidang antar-langkah ditolak), satu langkah
  di luar amplop menolak seluruh patch. Permintaan patch
  kosakata tertutup tanpa judul/isi/nama berkas, nonce sekali
  pakai + id tugas + hash rencana, parser respons ketat, deadline
  min(15 detik, sisa). Langkah patch memaksa taint dan
  langsung jalan tanpa izin baru. Taint penuh menutup semua diff observasi
  non-kosong, kandidat follow-up ter-taint, dan ulangi rencana
  ter-taint; taint tidak lepas di tengah run.
