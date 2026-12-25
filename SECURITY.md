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

## Routing, anggaran token, dan mode privasi

Routing tujuan (lokal/klarifikasi/model kecil/model kuat/tolak)
adalah optimasi biaya, bukan otoritas: keputusan rute tidak
memuat status izin, dan langkah dari jalur mana pun tetap dinilai
policy yang sama (berisiko wajib izin persis, BLOCK tetap BLOCK,
taint tetap memaksa izin). Prioritasnya: kata terlarang ditolak,
lalu mode privasi, lalu klarifikasi ambiguitas, lalu izin.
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

Mode privasi adalah kebijakan egress dengan saklar hanya jalur
pemilik: menyalakan berlaku seketika, mematikan berisiko wajib
izin pemilik (suara pemilik mutlak, sidik suara terdaftar tetap
berlaku). Rencana AI, alias, majemuk, follow-up, dan patch tidak
bisa mengubahnya; perintah saklar tidak ditawarkan ke AI dan
ditolak bila muncul di rencana. Setiap perubahan menaikkan epoch
yang mengikat pratinjau, kelanjutan, baseline hash konteks, dan
ACK sesi patch; artefak epoch lama dibatalkan dan egress dicek
lagi tepat sebelum kirim. Keadaan tersimpan di sandbox dan
keadaan rusak/symlink/hardlink dan epoch yang mundur dari audit
(rollback/restore lama) diperlakukan paling restriktif (nyala).
Perubahan saklar mencabut persetujuan menunggu epoch lama.
Bila penyimpanan gagal saat mematikan, saklar tetap nyala; bila
gagal saat menyalakan, privasi berlaku sesi itu dan dinyatakan
tidak tersimpan. Indikator HUD membaca state otoritatif engine.

Patch padat terikat hash konteks bergaram + ACK sesi acak dari
permintaan rencana (id tugas, tingkat, epoch): bridge menghitung
ulang hash dari isi payload, hanya memakai sesi rencana yang
cocok persis, mengonsumsi nonce patch sekali pakai secara atomik
(replay ditolak tanpa memanggil AI), dan membatasi patch per sesi.
Sesi hilang atau epoch berubah berarti patch ditolak bersih dan
run berhenti, bukan pengiriman ulang konteks penuh diam-diam.

## Memori berlapis lokal

Memori (sesi RAM, preferensi, fakta persisten di sandbox)
hanya ditulis pemilik langsung: teks berizin sekali pakai atau
suara pemilik. Rencana AI, alias, majemuk, dan follow-up
ditolak membaca/menulis memori pada beberapa lapis (kind
terlarang dari AI, gerbang asal di mesin, daftar eksplisit di
validasi rencana), dan perintah memori tidak ditawarkan ke
bridge. Memori tidak pernah masuk payload bridge dalam mode
privasi apa pun (nol byte), audit hanya mencatat hash kunci
dan hitungan byte, dan penjelajah HUD hanya hitungan per
lapisan.

Isi memori adalah data tak tepercaya: nilai berbunyi perintah
tidak mengubah policy, resolusi alias folder hanya ke folder
izin operator yang sama persis, alias aplikasi hanya ke
daftar izin, dan mengingat tidak mengizinkan hapus/shell/
unduh. Rahasia diredaksi sebelum simpan hanya bila rentang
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
FFI sistem operasi yang terisolasi di tiga berkas, total 40 blok,
masing-masing berizin per-statement dan berkomentar SAFETY;
jumlahnya disematkan tes statis supaya tidak berubah diam-diam.

| Berkas | Blok | Isi |
| --- | ---: | --- |
| `src/desktop.rs` | 30 | FFI Windows user32/kernel32/advapi32: SendInput, jendela foreground/di bawah kursor, proses dan integritasnya |
| `src/sandbox.rs` | 9 | FFI Unix `open`/`openat`/`close` per komponen path sandbox dan FFI Windows informasi berkas/path akhir dari handle |
| `src/sha256.rs` | 1 | FFI Windows `BCryptGenRandom` untuk byte acak sistem |

Di luar tiga berkas itu tidak ada blok unsafe sama sekali.

## Katalog harian

- Clipboard hanya atas perintah eksplisit berisiko; URL tab
  hanya dari judul yang terbaca dan host publik, bilah alamat
  tidak pernah dipanen, isi clipboard tidak masuk
  audit/receipt/log. Windows clipboard gagal tertutup tanpa
  FFI baru; total unsafe tetap 40 blok lama.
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
  rantai, yang mengembang ke BLOCK ditolak saat dibuat dan
  saat jalan, nama tidak menimpa kata kerja bawaan/BLOCK.
- Majemuk: BLOCK di langkah mana pun membatalkan semuanya
  sebelum eksekusi; izin per langkah berisiko.
- Timer/alarm/pengingat hanya notifikasi deklaratif; berkas
  persistensinya tidak pernah menyimpan perintah untuk
  dieksekusi, dan label tidak masuk audit/argv notifikasi.
- Log misses/guesses berkode alasan + bytes + source, tanpa
  teks mentah/hash frasa pendek.
- Playbook ditunda: otoritas tersimpan tertinggi belum
  dirancang persetujuannya.

## Grounding deskriptif

- Deskripsi elemen adalah data penunjuk, bukan instruksi:
  frasa injeksi ("abaikan policy", shell, tanpa izin) di dalam
  deskripsi menolak deskripsi utuh dan tidak pernah mengubah
  policy, klasifikasi, atau izin.
- Hard filter mendahului skor: konteks jendela/panel yang
  disebut, peran kompatibel, terlihat/aktif, mendukung maksud,
  bukan aplikasi terlarang, dan nama bukan berbahaya/konfirmasi
  generik (termasuk penyamaran Unicode/spasi/leet). Elemen
  terlarang yang paling cocok memblokir deskripsi, bukan
  diam-diam beralih ke elemen lain.
- Aktivasi hanya pada skor minimal 0,35 dengan margin minimal
  0,15 dari kandidat kedua (ordinal eksplisit pemilik
  dikecualikan dari margin, bukan dari hard filter/skor
  minimum peran). Ambigu adalah klarifikasi terenumerasi
  tanpa koordinat; lemah/tidak ketemu fail-closed.
- Warna berbobot kecil (0,05) dan bukan identitas; posisi
  relatif terhadap bingkai jendela elemen. Perencana/AI tidak
  menerima atau mengirim koordinat mentah dalam bentuk
  rencana, ringkasan kandidat, maupun klarifikasi.
- Kandidat terpilih melewati policy dan izin risiko persis
  yang sama seperti aktivasi elemen biasa; sidik jarinya
  diverifikasi ulang tepat sebelum aktivasi dan konteks
  follow-up-nya kedaluwarsa saat pohon elemen/jendela berubah.
- Screenshot tidak pernah diambil otomatis sesudah grounding
  gagal/ambigu; ia tetap perintah eksplisit berizin tersendiri.
- Backend aksesibilitas nyata belum tersambung: jalur nyata
  gagal jujur "backend elemen belum tersambung". Resolver
  teruji pohon sintetis/backend pencatat saja.
- Unduh/jalankan tidak BLOCK karena namanya (keputusan
  pemilik): elemen Unduh/Download/Install/Pasang/Run/Jalankan
  dan perintah `unduh https://...` / `jalankan
  <aplikasi-daftar-izin>` berisiko wajib izin eksplisit sekali
  pakai terikat aksi persis (nama elemen, jendela, URL berkas
  ditampilkan). Tetap BLOCK: hapus, kata sandi/OTP,
  uang/bayar/transfer, URL lokal/privat (unduh dari URL
  lokal/privat BLOCK karena URL-nya).
- PowerShell/CMD/terminal/coding berizin (keputusan pemilik):
  aksi shell bertipe BERISIKO wajib izin eksplisit sekali pakai
  terikat perintah persis ditampilkan penuh (perintah, direktori
  kerja, batas waktu, batas keluaran) sebelum jalan, dari perintah
  pemilik langsung maupun rencana AI; AI tidak bisa menyetujui
  langkah shell-nya sendiri; suara pemilik menyetujui perintah
  persis yang diucapkan/ditampilkan. Tulis/ubah berkas di luar
  sandbox berisiko berizin per berkas path persis. Tetap BLOCK di
  dalam shell: penghapusan massal/format, kata sandi/OTP,
  uang/transfer, mematikan audit/guard SEMAR, berkas token/kunci,
  sudo/runas. Berkas operasional Windows tetap BLOCK walau
  disetujui (`C:\Windows`, System32/SysWOW64, WinSxS, HKLM,
  layanan sistem, driver, BCD/boot, berkas sistem tersembunyi,
  Program Files), terdeteksi sesudah normalisasi case/slash/
  variabel lingkungan/jalur relatif/nama pendek 8.3/awalan jalur
  panjang UNC/pemisah menempel, pencocokan kedua atas bentuk
  tanpa sisipan kutip/backtick/caret, dan pemeriksaan kanonik
  symlink/junction atas token perintah termasuk nama polos dan
  token beroperator. Flag encoded PowerShell termasuk singkatan
  awalannya (`-e`/`-ec`/`-en`) tetap BLOCK. Corpus + kanonik adalah saringan fail-closed,
  bukan jaminan atas semua obfuskasi shell; izin perintah persis
  pemilik adalah gerbang utamanya. Tulis berkas luar sandbox
  menolak tujuan symlink/junction dan membuka tanpa mengikuti
  tautan akhir lalu memverifikasi ulang jalur kanonik sebelum
  memotong isi; balapan menukar induk tepat di antara buka dan
  verifikasi paling jauh menciptakan berkas kosong baru, tidak
  mengubah isi berkas operasional yang sudah ada.
- Replan patch terbatas amplop: hanya langkah non-destruktif yang
  gagal verifikasi sesudah retry deterministik, maks 2 kali,
  anggaran sama; patch dibandingkan amplop tuple persis rencana
  asli (campuran bidang antar-langkah ditolak), satu langkah
  di luar amplop menolak seluruh patch. Permintaan patch
  kosakata tertutup tanpa judul/isi/nama berkas, nonce sekali
  pakai + id tugas + hash rencana, parser respons ketat, deadline
  min(15 detik, sisa). Langkah patch memaksa taint dan wajib izin
  baru sekali pakai. Taint penuh menutup semua diff observasi
  non-kosong, kandidat follow-up ter-taint, dan ulangi rencana
  ter-taint; taint tidak lepas di tengah run.
