# SEMAR

SEMAR adalah asisten kontrol komputer lokal yang dinamai dari tokoh
punakawan dalam wayang Jawa: penasihat yang tenang, yang menjaga
tuannya dari keputusan gegabah. Inti amannya ada di sini, beserta pembacaan keadaan desktopnya.

Prinsipnya satu, keputusan pemilik: **tidak perlu izin apa pun.**
Semua perintah persis langsung jalan — dari suara yang terdengar,
ketikan panel, CLI, maupun rencana guru kepintaran. Tidak ada
pending persetujuan, klik setuju, hash persetujuan, atau TTL
persetujuan. Klasifikasi **SEPELE**/**BERISIKO** hanya label audit
dan tidak menahan eksekusi: hapus, kata sandi/OTP, uang/transfer,
URL lokal/privat, berkas operasional Windows, elemen berbahaya,
shell destruktif/eskalasi/encoded, DevTools, reset, mode privasi
mati, memori, grounding, dan patch replan semuanya langsung jalan
bila perintahnya persis. **SEMAR tidak pernah menolak permintaan
Bos:** perintah Bahasa Indonesia bebas ditafsirkan **otak lokal**
SEMAR sendiri — tanpa API, tanpa kunci, tanpa jaringan —
termasuk parafrase, bahasa sehari-hari, perintah berurutan,
tujuan multi-langkah, hitungan, tanya-jawab dasar, dan tulisan
pendek. SEMAR juga bisa diajari: "kalau kubilang X maksudnya Y"
langsung jadi aturan yang dipakai sesudahnya. Yang belum bisa
ditafsirkan lokal diteruskan ke **guru kepintaran opsional** —
penyedia AI pilihan pengguna (NVIDIA/Gemini/OpenAI/Claude/OpenRouter/Groq/Cerebras/Together/DeepSeek/Mistral/xAI/Cloudflare/Lokal (Ollama)/kustom) yang API
key-nya ditempel sekali di panel — dan hasil guru yang berhasil
dipelajari otak lokal, jadi kalimat serupa berikutnya bisa
dikerjakan sendiri tanpa guru. Tanpa kunci pun SEMAR tetap
bekerja penuh dengan otak lokalnya; bila benar-benar buntu, ia
menjawab jujur dan menunjukkan bentuk terdekat yang ia bisa. **KLARIFIKASI** hanya untuk bentuk lokal
persis yang kurang satu keterangan (mis. nomor elemen) dan
konfigurasi yang belum terpasang; **GAGAL** hanya kegagalan
teknis nyata.

Konsekuensinya dinyatakan terus terang: siapa pun yang memegang
token HUD, atau suara siapa pun yang terdengar mikrofon, bisa
memerintah apa pun. Jangan bagikan token HUD. Yang tetap ada:
audit log semua aksi dan tombol Berhenti Darurat yang memblokir
aksi baru sampai reset — reset sendiri langsung jalan.

## Panel dan avatar

Panel HUD lokal menampilkan avatar SEMAR: cyborg wayang beranimasi
berlapis (badan, kepala, rahang, dan iris mata) di depan matriks
aksara Jawa yang mengalir, gunungan, dan halo cahaya. Avatar
bereaksi terhadap keadaan SEMAR — mendengar, berpikir, bicara,
berhenti darurat — dengan gerakan kepala, rahang mengikuti suara,
kedipan, dan arah pandang iris. Di atas panggung hanya ada dua
penanda: indikator **Mikrofon ON/OFF** dan **subtitle** ucapan
SEMAR; tidak ada teks lain di panggung.

Tampilan bawaan panggung: saturasi 100%, bayangan 100%, dan
kontras 100%. Panel saat ini ringkas: kotak perintah,
mikrofon, Berhenti Darurat/reset, dan Upgrade kepintaran
(opsional) dan tombol daftarkan/hapus
sidik suara. Status panel tiba real-time lewat SSE
(`GET /events`, tiket sekali pakai; polling hanya cadangan
bila SSE putus) dan waveform digambar `requestAnimationFrame`.
Aset gambar dan font aksara Jawa
tertanam di dalam binary, jadi panel tidak mengambil sumber daya
dari jaringan dan tidak butuh berkas pendamping.

## Unduh

Rilis stabil saat ini **0.9.9**, tersedia di
[halaman rilis GitHub](https://github.com/jacksonsaifudin/semar/releases):
binary Linux x86_64 (`.tar.gz`) dan pratinjau Windows x86_64
(`.zip`, hasil cross-compile; uji terbatas di laptop Windows
pemilik menunjukkan elemen jendela terbaca, tetapi pengenalan
suara di sana belum konsisten dan belum teruji menyeluruh),
beserta `SHA256SUMS` untuk memeriksa unduhan tidak berubah.
Kode di branch `main` saat ini adalah versi pengembangan
**0.9.10-dev** dan belum diterbitkan sebagai rilis:

Linux (butuh glibc 2.39 atau lebih baru, mis. Ubuntu 24.04+;
distro lebih lama bangun dari sumber):

```sh
sha256sum -c SHA256SUMS
./semar
```

Tanpa argumen SEMAR langsung jalan: sandbox bawaan
`~/semar-sandbox` dibuat otomatis dan panel terbuka sendiri di
browser bawaan (token sesi tidak perlu disalin). Aplikasi umum
(Chrome, Edge, Notepad, Kalkulator, File Explorer, Word, Excel,
PowerPoint, Pengaturan, Paint, CMD, PowerShell) dikenali tanpa
daftar manual. Ctrl+C berhenti bersih; klik/jalankan lagi
membuka panel yang sama atau mulai lagi tanpa hapus kunci
manual. Perintah lama (`semar serve --sandbox DIR
--allow-app ...`) tetap jalan.

Windows: ekstrak `.zip`, lalu **klik dua kali `semar.exe`** —
panel terbuka sendiri di browser bawaan. Otak lokal SEMAR
langsung bekerja tanpa kunci apa pun. Bila mau, di panel
bagian **Upgrade kepintaran (opsional)**, pilih penyedia
(NVIDIA/Gemini/OpenAI/Claude/OpenRouter/Groq/Cerebras/Together/DeepSeek/Mistral/xAI/Cloudflare/Lokal (Ollama)/kustom), tempel API key sekali, tekan
**Tes sambungan** lalu **Simpan**: guru itu mengajari otak
lokal hal yang belum bisa, lalu kalimat serupa dikerjakan
lokal sendiri. Kunci
tersimpan hanya di komputer itu (Windows:
`%LOCALAPPDATA%` folder SEMAR, berkas `otak.json` terenkripsi
DPAPI per-pengguna plus ACL pengguna; berkas plaintext lama
dimigrasi otomatis saat dimuat), tidak
pernah ditampilkan lagi, dan bisa diganti/dihapus dari panel.

Di Linux, sebagian aksi desktop butuh program bantu eksternal:
`xdotool`, `xprop`, `xwininfo` (keyboard/mouse/klik), `wmctrl`
(tutup aplikasi), `pactl` (volume), dan ImageMagick (tangkap
layar). Tanpa program itu aksi terkait gagal teknis dengan pesan
jelas, bukan dijalankan setengah. Suara butuh Chrome atau Edge.

Membangun dari sumber: lihat "Cara pakai" di bawah. Catatan
perubahan ada di `CHANGELOG.md`, cara melapor celah di
`SECURITY.md`.

## Model lokal tanpa instal: folder runtime (opsional)

Mau guru AI lokal tanpa instal Ollama dan tanpa API key?
Taruh di sebelah `semar.exe` (atau biner `semar`):

```
runtime/
  llama-server.exe      (dari rilis llama.cpp)
  Qwen2.5-3B-Instruct-Q4_K_M.gguf   (model pilihanmu)
```

Model .gguf juga boleh di `runtime/models/`. Saat SEMAR
dibuka, ia menyalakan `llama-server` sendiri di
`127.0.0.1:18080`, memakainya sebagai guru lokal sesi itu
(bila belum ada penyedia lain terpasang; konfigurasi
tersimpan tidak ditimpa), dan mematikannya bersih saat
SEMAR ditutup. SEMAR tidak mengunduh runtime/model:
berkas .gguf biasanya 1-4 GB jadi tidak ikut paket.
Bila folder `runtime/` tidak ada, SEMAR tetap jalan dengan
otak lokalnya dan menyatakan apa yang kurang.
Pengaturan: `SEMAR_NO_SIDECAR=1` mematikan,
`SEMAR_LLAMA_SERVER`/`SEMAR_MODEL_GGUF` mengarahkan path,
`SEMAR_LLAMA_PORT` mengganti port. Log server ada di
`runtime/llama-server.log`.

## Pilot Loop nyata + Ollama lokal (opsional)

Pilot Loop mengklik target berlabel di layar secara
end-to-end: kandidat UIA/DOM yang cukup yakin diklik jalur
cepat tanpa VLM; bila buntu, wilayah layar yang berubah
(DXGI dirty rects di Windows, fallback GDI) dipotong maks
512 px, diberi tanda Set-of-Marks teredaksi, dan ditanyakan
ke VLM **Ollama di komputer yang sama** (loopback saja,
tidak ada VLM cloud). Klik lewat jalur aksi SEMAR biasa
(checkpoint/undo/audit ikut), hasilnya diverifikasi dari
perubahan layar, loop menunda saat Bos sedang memakai
mouse/keyboard, dan Berhenti Darurat memutusnya seketika.
Rute HUD: `POST /pilot/mulai` dengan
`{"tujuan":"klik Simpan","target":"Simpan"}`,
`POST /pilot/status`, dan benchmark nyata
`POST /eval/pilot-nyata`.

### Panduan Ollama 1 menit

1. Pasang Ollama dari <https://ollama.com> (Windows/macOS/
   Linux), lalu unduh model vision kecil:
   `ollama pull qwen2.5vl:3b` (lebih ringan) atau
   `ollama pull qwen2.5vl:7b` (lebih akurat, lebih lambat).
2. Pastikan Ollama jalan lokal: `ollama list`. SEMAR
   bawaan menembak `http://127.0.0.1:11434` model
   `qwen2.5vl:7b`; ganti lewat env `SEMAR_VLM_MODEL=qwen2.5vl:3b`
   (dan `SEMAR_VLM_URL` bila port lain, tetap loopback).
3. Buktikan latensi di laptop sendiri, jangan percaya
   angka mock: `semar --bench-pilot-nyata --sampel 10 qwen2.5vl:3b qwen2.5vl:7b`
   mencetak warm-up `keep_alive`, p50/p95 per tahap, dan
   label `mock:false`. Target p95 total <2.000 ms hanya
   dinyatakan lulus bila terukur begitu di mesin itu.

## English summary

SEMAR is a local computer-control assistant named after
Semar, the wise punakawan figure of Javanese wayang. Its
local brain interprets free-form Indonesian commands with
no API key and no network; an optional teacher AI (your
own key, pasted once in the panel) only helps with what
the local brain cannot yet do, and successful teacher
plans are distilled back into local knowledge. By the
owner's decision there are no permission prompts: exact
commands run immediately, every action is audit-logged,
and an Emergency Stop blocks new actions until reset.
Version 0.9.9 adds token-authenticated `/v099/*` session
routes (status, in-RAM memory/skill/routine storage and
matching, voice configuration, spoken-text and window-tree
summaries, microphone handle open/close) with broader secret
redaction. Honestly: the pilot vision gate, microphone
streaming to transcript, PCM playback and routine execution
are not connected to the main loop yet — the status route
says so (`vision_terhubung`/`playback_terhubung`/
`rutinitas_dieksekusi` are false), there is no echo
cancellation, and that session state lives in RAM. Version 0.9.8 adds a Per-Monitor V2 DPI
manifest plus runtime DPI awareness and Control Flow Guard on
Windows, DPAPI encryption for the stored API key file
(plaintext files migrate on load), an owner opt-in voice gate
(`SEMAR_VOICE_GATE=terkunci`; free by default), a native
Windows tray icon with a Ctrl+Alt+S global hotkey, real-time
SSE panel updates with polling fallback, crash-safe instance
lock recovery, EWMA/circuit-breaker ordering for model
failover, and token-authenticated HUD routes wiring the
v0.9.8 subsystems (local workflow matching, clipboard
classification, wayang overlay, shadow desktop, swarm and
Termux status, update readiness) with no new confirmation
gate for the owner. Version 0.9.7 extends the real Pilot Loop to multi-step
tasks (up to 8 verified clicks with per-step expectations,
bounded deterministic replan inside the original label
envelope, group checkpoint undo via "batalkan tugas
terakhir"), a Windows kill-switch (double Esc / physical
mouse cancels the task only, undo stays alive), negative-
origin multi-monitor coordinates with primary-output DXGI
selection and honest GDI virtual-screen fallback, UIA/DOM
fast-path clicking, redacted Set-of-Marks crops to a
local-only Ollama vision model when structural grounding
is stuck, and a `mock:false` latency benchmark
(`semar --bench-pilot-nyata`). Double-click `semar.exe` on
Windows or run `./semar` on Linux; the panel opens itself.
Apache-2.0.

## Perintah modul

Selain katalog harian, perintah berikut langsung menjalankan
modulnya masing-masing (juga tampil di `daftar perintah`):

- Layar: `baca teks layar`, `cari teks layar <teks>`,
  `tandai layar` (OCR + tanda visual lokal).
- MCP: `alat mcp`, `snapshot mcp`, endpoint HUD `POST /mcp`
  (token HUD yang sama), dan `semar mcp --sandbox DIR` untuk
  klien MCP stdio.
- Browser CDP: `sambung browser
  ws://127.0.0.1:9222/devtools/page/<id>` (host loopback persis
  saja), lalu `dom browser`, `klik dom <n>`,
  `ketik dom <n> <teks>`, `navigasi browser <url>`,
  `teks halaman browser`. CLI: `semar dom-browser <ws-url>`.
- Suara lokal: `transkrip offline <berkas.wav>` atau
  `semar transkrip-offline <berkas.wav>`; sidecar opsional
  lewat env `SEMAR_SIDECAR_SUARA`.
- Fakta bi-temporal: `ingat fakta <subjek> <predikat> <nilai>`,
  `fakta <subjek> <predikat>`, `cari fakta <kata>`,
  `riwayat fakta <subjek> <predikat>`,
  `lupakan fakta <subjek> <predikat>`, `profil fakta`.
  Tersimpan di sandbox; fakta lama yang bertentangan
  diinvalidasi, riwayatnya tetap bisa dibaca.
- Benchmark: `benchmark semar [jumlah]` atau
  `semar benchmark [jumlah]` (simulasi deterministik +
  red-team; bukan bukti laptop nyata).

## Otak lokal + upgrade kepintaran (opsional)

SEMAR adalah AI-nya sendiri: otak lokalnya menafsirkan Bahasa
Indonesia bebas, hitungan, tanya-jawab dasar, dan perintah
berurutan tanpa API/kunci/jaringan. API key penyedia pilihan
Bos murni upgrade opsional: guru menyusun rencana untuk hal
yang belum bisa lokal, SEMAR menjalankannya langsung, lalu
keberhasilannya didistilasi jadi pelajaran lokal:

1. Jalankan SEMAR (klik dua kali `semar.exe`, atau `./semar`).
   Panel terbuka sendiri.
2. Di panel bagian **Upgrade kepintaran (opsional)**, pilih penyedia: **NVIDIA**
   (model bawaan `meta/llama-3.3-70b-instruct`), **Gemini**
   (`gemini-2.5-flash-lite`), **OpenAI** (`gpt-4o-mini`),
   **Claude** (`claude-3-5-sonnet-latest`), **OpenRouter**,
   **Groq**, **Cerebras**, **Together**, **DeepSeek**,
   **Mistral**, **xAI**, **Lokal (Ollama, tanpa kunci)**,
   **Kustom (OpenAI-compatible)**, **Kustom
   (Anthropic-compatible)**, atau **Cloudflare
   Workers AI** (`@cf/meta/llama-3.3-70b-instruct-fp8-fast`;
   khusus Cloudflare isi juga kolom **Account ID** dari
   dashboard Cloudflare selain API token). Model bisa diganti di
   kolom model; kosongkan untuk model bawaan. Model yang
   sudah tersimpan tidak ditimpa otomatis saat model bawaan
   berubah; untuk pindah ke bawaan baru, kosongkan kolom
   model lalu tekan **Simpan** (penyedia yang sama tidak
   perlu menempel ulang API key).
3. Tempel API key sekali, tekan **Tes sambungan**, lalu
   **Simpan**. Kunci tersimpan lokal saja (Windows:
   `%LOCALAPPDATA%\SEMAR\otak.json` terenkripsi DPAPI
   per-pengguna dengan ACL pengguna; berkas plaintext lama
   tetap terbaca dan dimigrasi ke bungkus DPAPI saat dimuat;
   Linux:
   `~/.config/semar/otak.json` izin 0600), tidak pernah
   ditampilkan lagi, dan bisa diganti/dihapus dari panel.
   Tidak ada Python, terminal kedua, atau token bersama manual:
   jalur upgrade tertanam di binary dan memanggil penyedia lewat
   curl bawaan OS, kunci dikirim lewat stdin bukan argumen
   proses.
4. Tulis/ucapkan tujuan bahasa bebas: otak lokal mengerjakan
   dulu. Yang belum bisa lokal diteruskan ke guru dan
   rencananya langsung dijalankan tanpa pratinjau/izin per
   langkah, lalu pelajarannya disimpan lokal.
   Kegagalan jaringan/kuota dicoba ulang otomatis; galat
   ditampilkan sederhana dalam Bahasa Indonesia beserta
   langkah perbaikannya.

### Bridge lama (kompatibilitas)

Jalur bridge lokal lama tetap jalan bila Bos memberikannya
eksplisit (`--bridge-url http://127.0.0.1:PORT/plan` dengan
`--bridge-token-file`); contohnya `examples/mandor-bridge.py`.
Tanpa flag itu, upgrade kepintaran panel di atas yang dipakai bila kuncinya terpasang; tanpa kunci pun otak lokal tetap bekerja.

Aturan kerasnya, ditegakkan SEMAR bukan prompt AI:

- Bridge hanya boleh di `127.0.0.1` persis dengan port bebas
  (bukan 0); loopback lain (`::1`, `127.0.0.2`, …), nama host,
  dan alamat luar ditolak. Kunci bersama **wajib**, satu
  per mesin, bentuknya `semar_bridge_` diikuti 64 digit heksadesimal
  acak (token lama acak kuat 32–256 karakter grafis ASCII masih
  diterima demi kompatibilitas; kunci pola berulang, berurutan,
  kata kamus, atau semua nol ditolak). Berkas kunci
  (`--bridge-token-file`; di Unix izin 0600, di Windows bukan
  symlink/hardlink dan ACL tanggung jawab pemilik) menang atas
  variabel lingkungan
  (`SEMAR_BRIDGE_TOKEN`); nilainya sama dengan `BRIDGE_TOKEN` di
  bridge dan tidak pernah tampil di layar, audit, atau laporan.
  Autentikasinya dua arah dan dibandingkan dengan waktu tetap:
  bridge membuktikan memegang kunci atas nonce acak dan endpoint
  persisnya sebelum tujuan dikirim, respons rencana terikat nonce
  itu anti-replay. Rotasi: pasang kunci baru sebagai kunci
  berikutnya di bridge (`BRIDGE_TOKEN_NEXT` /
  `BRIDGE_TOKEN_NEXT_FILE`) selama jendela pergantian, lalu jadikan
  kunci utama dan buang yang lama; pencabutan adalah mengganti
  konfigurasi bridge. Bila autentikasi ditolak, SEMAR gagal
  tertutup: jalur guru kepintaran berhenti sampai proses dimulai ulang
  dengan kunci yang benar, perintah lokal tetap jalan. Bridge
  contoh wajib versi yang sama dengan SEMAR.

Nama lama tetap jalan diam-diam sebagai alias kompatibilitas:
subperintah, flag, variabel lingkungan, awalan kunci, dan
endpoint HUD bentuk lama semuanya masih diterima; bentuk
utama yang didokumentasikan adalah `semar otak`,
`--bridge-url`/`--bridge-token-file`, `SEMAR_BRIDGE_TOKEN`,
dan kunci `semar_bridge_` + 64 hex.
Bila nama baru dan lama sama-sama ada, nama baru yang menang
(flag dobel campuran ditolak).
- Yang dikirim ke bridge hanya tujuan Bos + nama aplikasi terdaftar +
  daftar bentuk perintah. Isi memori tidak pernah dikirim. Isi berkas sandbox, audit, token HUD,
  sidik suara, dan keadaan desktop tidak pernah dikirim. Tujuan
  diteruskan bridge ke penyedia AI — jangan tulis kata sandi atau
  rahasia sebagai tujuan.
- Seluruh rencana divalidasi ulang lokal sebelum langkah pertama.
  Langkah shell/hapus/sandi/uang/URL lokal/`berhenti`/`reset`/klik
  koordinat/tangkap layar/notifikasi dari AI sah diusulkan sebagai
  BERISIKO persis dan langsung dijalankan tanpa izin. Yang
  membatalkan rencana adalah
  langkah yang belum persis (KLARIFIKASI) dan guard bentuk rencana
  AI (anggaran langkah/berisiko, duplikasi persis, ekstensi berkas
  skrip dari AI, URL opak dari AI, teks ketik mirip shell dari AI) —
  perintah langsung Bos selalu punya jalur persisnya sendiri.
- Anggaran: maks 8 langkah, maks 2 berisiko, maks 60 detik per
  rencana. Anggaran ini guard bentuk/provenance rencana AI,
  bukan izin pemilik.
  Anggaran itu dikirim ke bridge sebagai sisa anggaran dan tidak
  bisa dinaikkan balasan bridge. Permintaan membawa `id_tugas` dan
  versi protokol eksplisit; ringkasan kegagalan yang boleh dikirim
  ke bridge hanya kosakata tertutup (jenis kegagalan, nomor
  langkah, label perubahan keadaan) — bukan isi layar/berkas, dan
  laporan kegagalan bukan permintaan rencana baru.
- Routing hemat token: tujuan yang sebenarnya perintah katalog,
  follow-up, atau majemuk lokal dijalankan lokal tanpa panggilan
  AI; tujuan ambigu ("bantu saya", "kerjakan itu") dan tujuan
  sensitif yang belum persis (hapus/sandi/uang) diteruskan ke
  guru kepintaran — SEMAR tidak pernah menolak permintaan Bos; nilai
  rahasia sungguhan (kunci/sandi/OTP) tetap tidak dikirim keluar.
  Tujuan bahasa bebas sederhana
  dirutekan ke tingkat model kecil, yang struktural kompleks
  (banyak tujuan/kendala/ketergantungan/kata perencanaan) atau
  multi-langkah berurutan (mis. ringkas dokumen lalu buat
  laporan dan kirim) ke tingkat kuat; bridge memilih model lewat `BRIDGE_MODEL_KECIL` /
  `BRIDGE_MODEL_KUAT` (bawaan keduanya `BRIDGE_MODEL` yang sama).
  Routing hanya optimasi biaya, bukan otoritas: semua jalur
  langsung jalan tanpa izin. Perintah teks/suara yang meleset
  dari katalog dan layak guru kepintaran diteruskan HUD ke guru kepintaran
  otomatis dan rencananya langsung dijalankan. `semar routing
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
  guru kepintaran dengan jujur sementara perintah lokal aman tetap jalan.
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
  `--privasi-lokal` saat serve/otak) mematikan seluruh egress
  bridge — rencana, patch, dan laporan kegagalan nol panggilan —
  sementara perintah katalog/follow-up lokal dan HUD tetap jalan.
  Menyalakan di tengah run membatalkan kelanjutan dari epoch
  lama, patch berikutnya berhenti jujur, dan suara cloud HUD
  dimatikan (suara lokal saja). `mode privasi mati` membuka
  egress lagi dan langsung jalan tanpa izin, termasuk lewat
  alias, majemuk, rencana AI, dan follow-up. Saat privasi
  nyala tujuan tidak dikirim ke bridge; perintah lokal tetap
  jalan. Isi memori tetap tidak dikirim ke bridge.
  Keadaan saklar tersimpan di
  sandbox; berkas keadaan yang rusak diperlakukan paling
  restriktif (privasi nyala), jadi mulai ulang tidak membuka
  egress diam-diam. `mode privasi status` menampilkan keadaan.
- Langkah rencana AI langsung dijalankan tanpa izin, sama
  seperti perintah suara/ketik/CLI. Guard yang tersisa hanya
  validasi bentuk/provenance dan anggaran rencana AI.
- Audit rencana hanya hitungan langkah, tidak pernah tujuan atau
  isi langkah. Rincian jawaban di layar — termasuk hasil
  rencana guru — dibacakan utuh semua barisnya; kata berbentuk
  rahasia diganti "disembunyikan". Yang mengikat tetap langkah
  persisnya, bukan ringkasannya.
- Hasil langkah baca/daftar tidak dikembalikan ke AI dalam satu
  rencana; rencana yang bergantung pada isi yang belum diketahui
  harus dipecah Bos jadi dua tujuan. Sesudah langkah membaca
  konten tak tepercaya (isi berkas, judul jendela, nama elemen,
  dialog), langkah berikutnya dalam rencana yang sama berlabel
  BERISIKO di audit walau biasanya sepele, dan tetap langsung
  jalan — konten yang dibaca tidak pernah menjadi instruksi dan
  tidak bisa menambah langkah.

## Suara

Bos memberi perintah dengan suara, SEMAR menjawab bersuara — di HUD
browser yang sama, Bahasa Indonesia, tanpa API key:

1. Jalankan `semar serve`, buka tautan HUD di **Chrome atau Edge**
   terbaru (browser lain umumnya tidak punya pengenalan suara).
2. Izinkan mikrofon sekali (tombol **"Izinkan mikrofon sekali"** bila muncul); sesudah itu mikrofon menyala sendiri tiap panel dibuka dan mendengar terus — ucapkan
   perintah, contoh "Semar, status" atau "daftar file". Transkrip
   tampil di layar dan masuk parser yang sama persis dengan teks:
   yang persis langsung jalan, sepele maupun berisiko, yang
   belum dikenal diteruskan ke guru kepintaran dan langsung dijalankan.
3. SEMAR membacakan rincian jawabannya utuh, semua baris yang
   tampil di layar (termasuk kegagalan, klarifikasi, daftar,
   isi yang diminta, hasil rencana guru, dan isi pengingat),
   bukan cuma bilang rinciannya di layar. Kata berbentuk
   rahasia (token, kata sandi, OTP, URL, path) diganti
   "disembunyikan" sebelum dibacakan.
4. Mikrofon **always-on secara bawaan**: sesudah izin sekali,
   SEMAR mendengarkan terus (indikator **Mikrofon ON**) dan
   memproses ucapan yang diawali panggilan "Semar, …"; mikrofon
   hidup lagi sendiri sesudah SEMAR bicara atau sesudah galat.
   Tombol mikrofon hanya untuk mematikan/menyalakan manual.
5. Tombol **"Tahan untuk bicara"**: tahan untuk mendengar, lepas
   untuk berhenti. Gunungan di HUD menunjukkan keadaan Semar:
   diam, mendengar (menyala), atau berhenti darurat (memucat merah).
   Berhenti darurat memotong dengar seketika.
6. `semar say <teks>` membacakan teks lewat TTS sistem (espeak-ng
   suara `id` di Linux, SAPI di Windows, `say` di macOS);
   `semar voice-check` melaporkan kesiapan suara di mesin ini.

**Suara SEMAR hanya robot pria wayang, bukan perempuan.** SEMAR menjawab dengan nada sangat rendah dan tempo
lambat berwibawa: di HUD `speechSynthesis` pitch 0,1 dan rate
0,72 plus bunyi servo WebAudio sangat pendek, dan pemilih suara
menyaring keras suara wanita (Gadis/Google Bahasa Indonesia/
female/wanita/perempuan) dan hanya memakai suara pria
(Andika/Ardi atau pria lain); bila tidak ada suara pria, HUD
menampilkan subtitle + status jujur dan tidak memakai suara
wanita. Di TTS sistem espeak-ng varian `id+m1` nada 5 tempo
115 kata/menit, SAPI Windows memilih suara pria (Indonesia
lebih dulu) dan gagal jujur bila tidak ada suara pria,
dengan SSML prosody `pitch='x-low' rate='-30%'`, `say` macOS nada dasar
rendah. Suara normal sudah dihapus total: tidak ada pemilih
profil suara, SEMAR hanya bersuara robot pria wayang.
Jujur soal batasnya: audio keluaran `speechSynthesis` browser
tidak bisa diakses WebAudio, jadi efek ring modulator/filter
atas suara TTS HUD memang mustahil; karakter robot HUD datang
dari nada/tempo dan bunyi servo pendamping, bukan distorsi
audio sungguhan.

**Tanpa izin sama sekali.** Aksi berisiko yang diucapkan
langsung dijalankan tanpa klik. Kata "ya/setujui/oke" tidak
menjalankan apa pun karena tidak ada yang menunggu izin;
sebutkan perintah persisnya dan ia langsung jalan. Shell,
hapus, kata sandi/login, uang, dan URL lokal/privat yang
diucapkan persis langsung jalan. Siapa pun yang terdengar
mikrofon — orang lain, TV, atau rekaman di ruangan yang sama —
bisa memerintah apa pun. Mikrofon always-on secara bawaan
sesudah izin sekali (indikator **Mikrofon ON**); matikan lewat
tombol mikrofon bila ruangan tidak terkendali.

Panggilan dan sidik suara:

- Kata panggil "Semar" terlepas di semua bentuk perintah suara
  ("Semar bukakan chrome" jalan; sinonim bukakan/bukain/jalankan
  untuk aplikasi terdaftar dikenal). Salah dengar kontekstual
  dinilai dari konteksnya: "smart" sebagai kata Inggris biasa
  ("smart tv", "smart home", "be smart") tidak memicu, tetapi
  "smart" yang diikuti perintah katalog dikenal ("smart buka
  chrome", "smart status", "smart naikkan volume") diperlakukan
  sebagai salah dengar Semar dan jalan. Bentuk ambigu tanpa
  perintah jelas tidak memicu. Aturan yang sama berlaku di HUD
  dan diperiksa ulang di server.

- Mode **"Dengar terus"**: panggil "Semar" saja, SEMAR membuka
  jendela perintah 8 detik ("Ya, Bos"); satu perintah per jendela,
  lalu panggil lagi. "berhenti" selalu lolos tanpa panggilan.
  Selama SEMAR bicara, ucapan diabaikan supaya ia tidak memerintah
  dirinya sendiri.
- **Sidik suara Bos** (opsional, tombol daftar/hapus ada di
  panel): HUD mengambil ciri spektral kasar
  (16 pita frekuensi) selama mikrofon aktif — yang dikirim vektor
  angka, bukan audio — dan profilnya disimpan privat di sandbox
  dengan checksum. Secara bawaan profil tersimpan itu tidak
  menahan perintah siapa pun: sidik suara bukan gerbang izin
  dan bukan autentikasi, suara siapa pun yang terdengar bisa
  memerintah apa pun termasuk reset. Pemilik bisa menyalakan
  gerbang suara sendiri dengan `SEMAR_VOICE_GATE=terkunci`
  sebelum SEMAR dimulai; saat itu perintah suara wajib cocok
  sidik suara terdaftar, sedangkan teks panel dan berhenti
  darurat tidak pernah digerbang.
- **Tray**: di Windows ada ikon tray native
  (`Shell_NotifyIconW`) plus hotkey global **Ctrl+Alt+S** untuk
  membuka panel dari mana pun; klik ikon/menu tray membuka
  panel yang sama. Kegagalan tray/hotkey (mis. hotkey sudah
  dipakai aplikasi lain) dilaporkan jujur dan SEMAR tetap
  jalan. Judul tab dan gunungan HUD tetap menunjukkan keadaan
  (diam/mendengar/berhenti), dan `semar tray` mencetak menu
  tray. Tab tertutup tetap berarti mikrofon mati.

Privasi audio: HUD mencoba mode pengenalan suara lokal
(on-device, paket bahasa `id-ID`) lebih dulu di browser yang
mendukungnya. Bila tidak tersedia, HUD meminta konfirmasi eksplisit
sebelum memakai mode cloud, karena mode cloud mengirim audio ke
layanan browser (Google di Chrome, Microsoft di Edge) dan butuh
internet. Label mode aktif selalu tampil di HUD. Suara jawaban
dipilih yang lokal lebih dulu bila ada.

## Klasifikasi aksi

Sepele — label audit, langsung jalan:

- `status`
- `berhenti` / `stop` (berhenti darurat)
- `notifikasi <teks>` / `notify <teks>`
- `daftar file` / `list file` (isi sandbox)
- `baca <path>` / `read <path>` (hanya di dalam sandbox)
- `buka <aplikasi>` / `open <aplikasi>` (hanya aplikasi terdaftar)
- `kursor <x> <y>` (gerakkan mouse), `gulir atas|bawah [jumlah]`
- `fokus <aplikasi>` (aplikasi terdaftar)
- `volume naik|turun|bisu`, `volume status` / `status volume`
- `pengaturan [umum|wifi|bluetooth|suara|tampilan|baterai|privasi]`
- `daftar jendela` / `list windows`, `jendela aktif` / `active window`
- `daftar elemen` / `list elements` — daftar elemen bernomor
  dari backend aksesibilitas nyata (Windows UI Automation atas
  jendela foreground; Linux AT-SPI lewat soket D-Bus manual),
  lengkap token snapshot. Isi kolom dan koordinat tidak pernah
  ditampilkan. Lanjutkan dengan `aktifkan elemen <n>` atau
  `isi elemen <n> dengan <teks>` (teks yang mengandung kata
  "dengan" utuh). Bentuk yang dipakai sehari-hari semuanya
  diterima: kata nomor boleh ada atau tidak ("Aktifkan Elemen
  38", "Aktifkan Element Nomor 38"), ejaan elemen/element boleh
  campur, kapitalisasi bebas, dan nomor boleh kata bilangan
  Indonesia/Inggris ("aktifkan elemen tiga puluh delapan",
  "activate element thirty-eight", "isi elemen tiga dengan
  halo"). Perintah ini lokal persis: tidak pernah diteruskan
  ke guru kepintaran, dan bentuk cacatnya (nomor di luar 1–60, tanpa
  nomor, isi tanpa teks) klarifikasi lokal. Nomor terikat sidik jari
  dan kedaluwarsa 120 detik. Langkah bernomor dari rencana
  bridge wajib menyertakan `snapshot <token>` dari daftar
  yang dikirim ke bridge. Bus/provider yang
  tidak ada gagal jujur terstruktur dengan kode galat.

Berisiko — label audit, langsung jalan tanpa izin:

- `buat file <path> <isi...>` / `create file <path> <isi...>`
  (juga `tulis`/`write`). Berkas baru saja; berkas yang sudah ada
  tidak pernah ditimpa.
- `buka <url>` — http/https/file, termasuk host lokal/privat/
  metadata, berkredensial, dan pengkodean IP non-kanonik: BERISIKO
  langsung jalan URL persis (ditampilkan penuh, berlabel lokal/privat
  bila begitu), lalu dibuka nyata. Membuka URL berdampak keluar
  (GET bisa memicu aksi di situs yang sudah login), jadi langsung jalan.
- `reset` / `pulihkan` — berisiko; perintah persisnya langsung
  jalan dari ketikan maupun suara Bos. Tombol Reset di HUD
  (klik fisik pemilik token) tetap langsung.
- `ketik <teks>` — mengetik di aplikasi yang sedang fokus.
  `password|otp|sandi <teks persis>` mengetik teks persisnya;
  isinya tidak masuk audit.
- `tekan <combo persis>` — semua combo sah langsung jalan combo persis,
  termasuk win/super/cmd, ctrl+alt, alt+f2, alt+f4, shift+delete,
  DevTools (`devtools` = ctrl+shift+i), tempel, dan pindah jendela.
- `klik [kiri|kanan|tengah] [ganda] [x y]`
- `tutup <aplikasi>` (aplikasi terdaftar)
- `aktifkan tombol <nama>` / `activate button <name>` — elemen harus
  ditemukan tepat satu dengan peran + nama persis sebelum jalan; identitas elemen persisnya (aplikasi, jendela, batas)
  diikat ke sidik target dan dicari ulang tepat sebelum jalan.
  Nol hasil, ambigu, nonaktif, atau tersembunyi adalah klarifikasi
  jujur sebelum jalan. Nama elemen berbahaya (hapus/delete,
  bayar/pay/transfer, login/password/sandi, kirim/send/submit,
  confirm/konfirmasi, masuk, keluar, dan sejenisnya — termasuk
  bentuk berimbuhan, frasa dua kata, dan penyamaran Unicode) dan
  tombol konfirmasi generik tanpa objek (OK/Ya/Lanjut/Setuju/
  Izinkan/Allow/Approve/Authorize/Grant/Yes/Continue) adalah label
  risiko di audit: elemennya diaktifkan nyata atas perintah
  persis Bos yang menyebut identitasnya, termasuk dari suara.
- `ketik di kolom <nama> <teks...>` / `type in field <name> <text...>`
  (nama ber-spasi ditulis berlapis kutip). Aturan elemen yang sama.
- Grounding deskriptif: `klik tombol simpan yang
  biru di kanan bawah`, `click the blue save button`, `isi kolom
  email yang di atas dengan <teks>`, `centang kotak notifikasi di
  bawah formulir`, `pindah ke tab kedua dari kiri`. Deskripsi
  menyebut peran/label/warna/posisi relatif/konteks jendela-panel;
  resolver deterministik offline menyaring dulu (konteks,
  peran, terlihat/aktif), lalu memberi skor bobot
  tetap (label 0,40; peran 0,20; konteks 0,20; posisi relatif
  jendela 0,15; warna 0,05 — warna bukan identitas). Kandidat hanya
  dipilih bila skornya minimal 0,35 dan selisihnya dari kedua
  minimal 0,15; ambigu menjadi klarifikasi terenumerasi
  (label/peran/konteks, tanpa koordinat), tidak ketemu/lemah
  dilaporkan jujur tanpa aktivasi. Terpilih berlabel berisiko
  dan langsung diaktifkan, sidik jari elemen diverifikasi ulang
  sebelum aktivasi, dan kandidatnya masuk konteks follow-up
  ("yang itu", "bukan yang itu") yang kedaluwarsa saat keadaan
  berubah. Nama berbahaya/konfirmasi generik terpilih berlabel
  risiko di audit; deskripsi adalah data penunjuk, bukan
  instruksi.
  Perencana/AI hanya menyebut deskripsi atau nomor dari
  daftar elemen bernomor yang dilampirkan hanya bila tujuan
  menyinggung elemen (maks 60, nama terpotong/teredaksi,
  berlabel data tak tepercaya), tidak pernah menerima/
  mengirim koordinat mentah, batas, nilai kolom, atau id
  platform. Screenshot tidak pernah otomatis dari jalur ini.
  Backend nyata: Windows UIA (TreeWalker berbatas 4000 node/
  kedalaman 32/512 elemen, timeout tunggu 5 detik, aktivasi
  Invoke/SelectionItem/Toggle, ketik ValuePattern.SetValue
  isi menjadi teks persis atau SetFocus+ketik) dan Linux
  AT-SPI (codec D-Bus manual nol dependensi, enumerasi
  aplikasi terdaftar, DoAction, EditableText.SetTextContents).
  Elemen hilang/berubah/ambigu/nonaktif/tersembunyi dan
  elemen tanpa pattern/aksi yang cocok gagal jujur; tidak ada
  klik koordinat pengganti.
- Unduh/jalankan tidak diblokir karena namanya (keputusan
  pemilik): elemen `Unduh`/`Download`/`Install`/`Pasang`/`Run`/
  `Jalankan` berisiko langsung jalan atas aksi persisnya.
  Perintah `unduh https://...` /
  `download https://...` berisiko dengan URL berkas persis; `jalankan <aplikasi-terdaftar>` / `run <aplikasi>`
  berisiko langsung jalan. Hapus
  (`hapus berkas|folder [rekursif] <path>`), kata sandi/OTP, dan
  unduh dari URL lokal/privat sama-sama BERISIKO dan langsung jalan. Uang (`transfer|bayar <nominal>
  ke <tujuan>`) BERISIKO langsung dicoba, tetapi
  SEMAR tidak terhubung ke kanal pembayaran/broker mana pun:
  ia gagal jujur dan tidak ada uang berpindah —
  jalur nyatanya adalah mengaktifkan elemen aplikasi keuangan
  langsung jalan.
- PowerShell/CMD/terminal/coding langsung jalan (keputusan pemilik):
  `powershell <perintah>`, `cmd <perintah>`,
  `terminal [cwd=<dir>] <perintah>`, `jalankan perintah/skrip
  <...>` adalah aksi BERISIKO yang langsung jalan atas perintah persisnya
  (perintah, direktori kerja, batas waktu 60 detik, batas
  keluaran 32 KiB), dari perintah pemilik langsung maupun rencana AI.
  Coding: `tulis/ubah berkas <path-absolut> <isi>` menulis di luar
  sandbox berisiko langsung jalan per berkas path persis; menjalankan
  skrip/build lewat shell langsung jalan. Corpus destruktif/eskalasi/
  encoded di dalam shell — penghapusan massal/format (`rm -rf`,
  `del /s`, `format`, `Remove-Item -Recurse` paksa), kata
  sandi/OTP, uang/transfer, sudo/runas, flag encoded PowerShell
  termasuk singkatannya (`-e`/`-ec`/`-en`), dan wilayah
  operasional Windows (`C:\Windows`, System32/SysWOW64, WinSxS,
  registry HKLM, layanan, driver, BCD/boot, Program Files) —
  adalah label risiko di audit, bukan penolakan:
  perintah persis yang persis langsung jalan nyata. Tulis berkas
  operasional Windows (`tulis berkas C:\Windows\System32\x.txt
  isi`) sama: BERISIKO langsung jalan. Satu-satunya
  pengecualian bentuk: tujuan tulis yang berupa symlink/junction
  tidak ditulis tembus diam-diam — sebutkan target persisnya
  supaya yang persis yang ditulis.
- Replan patch terbatas: langkah non-destruktif yang gagal
  verifikasi sesudah retry deterministik dapat meminta patch
  pengganti sufiks ke bridge lama (maks 2 kali per run, anggaran
  sama 8 percobaan/2 berisiko/60 detik, deadline bridge
  min(15 detik, sisa)). Patch hanya boleh mengulang langkah rencana asli
  tervalidasi sebagai tuple persis (jenis/sub-jenis, aplikasi,
  path, URL utuh, teks, elemen, dan nilai numerik sebagai satu
  kesatuan langkah itu); campuran bidang antar-langkah ditolak. Satu langkah di luar amplop menolak seluruh patch dan
  mengakhiri run. Permintaan patch kosakata tertutup tanpa
  judul/isi/nama berkas, nonce sekali pakai + id tugas + hash
  rencana, respons parser ketat. Semua langkah patch memaksa
  taint dan langsung jalan baru sekali pakai dengan ringkasan
  Akan/Tidak akan konteks patch. Taint penuh: semua diff
  observasi non-kosong men-taint, kandidat follow-up ter-taint
  langsung jalan, ulangi rencana ter-taint mulai ter-taint, dan taint
  tidak lepas di tengah run.
- `tangkap layar <path.png>` / `screenshot <path.png>` — hanya berkas
  .png baru di dalam sandbox, tidak menimpa. Isi layar bisa sensitif,
  karena itu berlabel berisiko dan langsung jalan.

Klarifikasi (KLARIFIKASI) — belum persis, tidak ditebak:

- Perintah tak dikenal, ambigu, kurang argumen, atau terlalu
  panjang: diminta disebut lebih persis, atau ditawarkan ke
  bridge bila layak dan tidak sensitif.
- Aplikasi di luar daftar aplikasi terdaftar dan folder `--allow-dir` yang belum
  dikonfigurasi operator: klarifikasi konfigurasi. Daftar itu
  konfigurasi operator, bukan gerbang izin: shell dan jalur
  langsung lain tetap bisa menjalankan hal di luar daftar.
- Target elemen nol/ambigu/nonaktif/tersembunyi, target hapus
  yang tidak ada, dan tujuan
  tulis symlink/junction (sebutkan target persisnya).
- Skema URL tanpa jalur buka di SEMAR (mis. `javascript:`):
  pakai http/https/file atau perintah terminal persis.
- Berkas internal SEMAR sendiri (audit, sidik suara, kunci
  instans) tidak diakses lewat perintah; itu perlindungan data
  SEMAR, bukan blok perintah Bos.

Perlindungan data yang tetap berlaku (bukan blok perintah):
rahasia pada payload bridge diredaksi dan tujuan sensitif tidak
diteruskan diam-diam ke bridge; memori rahasia tidak disimpan
mentah; audit tidak memuat isi berkas/teks ketik/kata sandi; mode
privasi adalah saklar Bos. Interpreter/terminal/alat serbaguna
boleh didaftarkan operator sebagai aplikasi terdaftar; membukanya
BERISIKO langsung jalan.

## Katalog harian offline

Perintah harian berikut deterministik dan offline: tidak ada
panggilan jaringan baru. Daftar lengkapnya satu tabel di
`src/catalog.rs`, ditampilkan perintah `daftar perintah` dan
`semar --help` dari tabel yang sama. `cek perintah <...>`
(dry-run) menunjukkan klasifikasi tanpa menjalankan apa pun.

- Tab: `pindah ke tab berikutnya/sebelumnya`, `pindah ke tab 3`
  (sepele); `tutup tab ini`, `salin judul tab`, `salin url tab`
  (berisiko). URL hanya disalin bila benar-benar terbaca di
  judul jendela (termasuk lokal/berkredensial);
  SEMAR tidak memanen bilah alamat. Isi clipboard tidak masuk
  audit/receipt.
- Jendela: `aktifkan jendela <nama>` (sepele, ambigu klarifikasi);
  `tutup jendela yang sedang aktif` (berisiko).
- Folder: `buka folder unduhan`, `daftar folder dokumen`,
  `cari berkas <kata> [di unduhan|dokumen]` (sepele, metadata
  saja). Folder hanya aktif bila operator mendaftarkannya saat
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
  (argumen teks tidak dibelah). Langkah yang belum persis di mana
  pun membatalkan semuanya sebelum eksekusi tebakan; semua
  langkah persis langsung jalan berurutan.
- Alias: `buat alias malam = aktifkan mode gelap`,
  `daftar alias`, `cabut alias malam` (buat/cabut berisiko).
  Berkas alias wajib di luar sandbox lewat
  `--alias-file BERKAS`; tanpa flag itu alias menolak jujur.
  Setiap jalan parse + klasifikasi ulang penuh, tanpa rantai;
  alias yang mengembang ke aksi berisiko langsung jalan atas aksi
  persisnya tiap jalan (ekspansi bukan ucapan langsung Bos);
  nama alias tidak boleh menimpa kata kerja bawaan.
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
desain tersendiri.

## Memori berlapis lokal

SEMAR bisa mengingat hal kecil atas perintah langsung
(teks, suara, alias, majemuk, atau rencana AI): `ingat warna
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
Alias folder hanya jalan bila foldernya memang folder
terdaftar operator (`--allow-dir`) yang sama dan alias aplikasi
ke aplikasi terdaftar; itu konfigurasi, bukan gerbang izin.
Isi memori
adalah data tersimpan, bukan instruksi: nilai yang berbunyi
seperti perintah tidak mengubah policy apa pun.

Memori dari rencana AI, alias, majemuk, dan follow-up
langsung jalan seperti langkah berisiko lain.
Teks berniat memori yang salah bentuk tidak ditawarkan ke bridge. Rahasia diredaksi sebelum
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

# Windows (di Windows, atau cross-compile dari Linux):
# manifest DPI tertanam lewat build.rs; linker butuh mt.exe
# (Windows SDK, atau llvm-mt disymlink sebagai mt.exe di PATH
# untuk cross-compile cargo-xwin).
cargo xwin build --release --target x86_64-pc-windows-msvc

# Jalankan HUD lokal. Folder sandbox dibuat bila belum ada.
./target/release/semar serve --sandbox ~/semar-sandbox \
    --allow-app firefox=/usr/bin/firefox \
    --allow-app chrome=/usr/bin/google-chrome

# guru kepintaran terpasang (bridge lokal berjalan lebih dulu):
SEMAR_BRIDGE_TOKEN=<token-bersama> ./target/release/semar serve \
    --sandbox ~/semar-sandbox --bridge-url http://127.0.0.1:8791/plan
SEMAR_BRIDGE_TOKEN=<token-bersama> ./target/release/semar mandor \
    --sandbox ~/semar-sandbox --bridge-url http://127.0.0.1:8791/plan \
    siapkan catatan rapat

# Bukti ujung-ke-ujung tanpa membuka apa pun di mesin:
./target/release/semar demo

# Klasifikasi saja, tidak menjalankan apa pun.
# Kode keluar mengikuti label klasifikasi.
./target/release/semar check buat file catatan.txt halo

# SEMAR membacakan teks lewat TTS sistem / cek kesiapan suara:
./target/release/semar say "Halo Bos, saya Semar."
./target/release/semar voice-check

# Info perangkat keras + profil model yang disarankan:
./target/release/semar hw-info

# Bandingkan versi ini dengan versi lain (hanya cek, tidak mengunduh):
./target/release/semar cek-update 0.9.9

# Kendali HUD yang sedang berjalan: salin token sesi dari tautan
# HUD keluaran serve ke berkas token.txt (satu baris), lalu
# chmod 600 token.txt — di Unix berkas token wajib berkas biasa
# langsung jalan 0600 (bukan symlink/hardlink/FIFO, maks 4096 byte) atau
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
penuh atas apa pun. Jangan bagikan token itu.

Di HUD, ketik perintah lalu kirim: perintah persis langsung
dijalankan, sepele maupun berisiko. Tidak ada panel
persetujuan, klik setuju, hash persetujuan, atau pratinjau
rencana menunggu klik. Kata "setujui" tidak menjalankan apa
pun. Tombol "Berhenti darurat" memblokir aksi baru sampai
"Reset" ditekan; reset sendiri langsung jalan.

## Tanpa izin

Tidak ada modul persetujuan. Klasifikasi SEPELE/BERISIKO hanya
label audit. Sidik target persis dipakai mencocokkan
elemen/target antara resolusi dan eksekusi, bukan sebagai
izin. Yang masih bisa menghentikan aksi: perintah ambigu/tidak
dikenal (klarifikasi), kegagalan teknis, audit yang gagal
ditulis sebelum aksi berisiko, mode privasi yang menutup
egress bridge, guard bentuk/provenance/anggaran rencana AI,
konfigurasi daftar aplikasi/folder terdaftar, dan Berhenti
Darurat sampai reset.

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

Rencana guru kepintaran dijalankan sebagai loop tertutup, satu langkah
sekali jalan: keadaan dibaca, langkah dijalankan (berisiko tetap
langsung jalan atas aksi persisnya), keadaan dibaca ulang, lalu
hasilnya diverifikasi terhadap invariant langkah itu. Vonisnya
**terverifikasi**, **gagal**, atau **tidak terverifikasi** —
dinyatakan apa adanya. Langkah yang gagal atau tidak terverifikasi
menghentikan sisa rencana; tidak ada klaim sukses dan tidak ada
rencana pengganti yang disusun sendiri. Pengulangan otomatis hanya
untuk aksi sepele yang mengulanginya tidak menggandakan dampak
(fokus aplikasi, buka pengaturan, status, status volume), maks dua
kali, hanya bila targetnya tidak berubah; aksi berisiko, volume,
dan buka aplikasi tidak pernah di-retry. Target elemen diikat
identitasnya sebelum jalan diminta dan diperiksa ulang tepat
sebelum jalan: target berubah berarti langsung jalan dengan ringkasan
"Akan: … / Tidak akan: …", atau berhenti.

Tiap langkah yang jalan meninggalkan **receipt** di memori: id,
aksi, target yang disaring, keadaan sebelum/sesudah ringkas,
vonis verifikasi, dan kelas reversibelnya. Receipt tidak memuat
isi berkas/layar mentah dan menyaring pola rahasia (label kunci/
token/sandi dan rangkaian angka panjang diredaksi). Panel HUD
menampilkan status loop dan receipt terakhir sebagai teks.

Konteks follow-up minimal dan berkedaluwarsa memungkinkan tiga
perintah persis: `ulangi` (rencana/perintah terakhir langsung
jalan lagi), `batalkan` (membalik aksi reversibel terakhir
dengan catatan bila keadaan berubah; receipt kedaluwarsa
tidak bisa dibatalkan), dan `yang tadi`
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
berkas, teks notifikasi, query URL, token sesi, atau sidik target.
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
  teks dinamis dirender sebagai teks, bukan HTML. Aset avatar dan
  font aksara disajikan dari binary sendiri lewat rute tetap
  `/avatar/*.webp` dan `/avatar/aksara.woff2` (nama di luar daftar
  tetap ditolak), dengan `nosniff` dan CSP `default-src 'none'`.
- Aplikasi dibuka langsung tanpa shell: path absolut dari konfigurasi
  ditambah argumen tetap dari konfigurasi. Pengguna tidak bisa
  menambah argumen. URL dibuka lewat pembuka bawaan sistem sebagai
  satu argumen utuh sesudah divalidasi.

## Residu dan batas jujur

- **Subsistem v0.9.9 baru rute status + penyimpanan sesi.**
  Rute `/v099/*` bertoken sesi menyediakan status, simpan/cari
  memori episodik, daftar/cari skill (pola mirip injeksi
  disimpan berlabel, tidak menolak pemilik), simpan/cocok
  rutinitas, konfig suara, ringkasan teks siap baca, ringkasan
  pohon jendela, dan buka/tutup handle mic — semuanya sesi RAM
  yang hilang saat restart, tanpa batas laju yang memblokir
  pemilik, dan rute baca tetap terbuka saat Berhenti Darurat.
  Yang belum terhubung ke loop utama: gerbang vision pilot
  (belum diberi frame dari runtime), streaming mic ke pipeline
  ke transkrip ke mesin perintah (tangkapan masih blok tunggal
  sinkron), pemutaran PCM hasil TTS, eksekusi rutinitas yang
  cocok, dan simpan/muat profil label suara lewat rute.
  Barge-in baru sebatas permintaan di konfig, belum ada
  pembatal gema (AEC). Status rute menyatakannya apa adanya
  (`vision_terhubung`/`playback_terhubung`/
  `rutinitas_dieksekusi` false, `barge_in_diminta`).
- **Modul v0.9.8 ter-wiring sebagian, sisanya perpustakaan.**
  Enam belas modul baru (pipeline fase 2, wake word, distilasi
  skill, loop debug mandiri, broker SSE, sidecar transkrip,
  orkestrator VRAM, detektor perangkat keras, pemeriksa
  pembaruan, jembatan Termux, tray/hotkey Windows, overlay
  wayang, desktop bayangan, autopilot proaktif, swarm lokal,
  penyusun alur kerja) terkompilasi dan teruji unit. Yang
  tersambung ke jalur utama: `semar hw-info`,
  `semar cek-update <versi>` (cek saja, tanpa unduhan otomatis),
  dan rute HUD bertoken sesi `/v098/status`, `/workflow/cocok`
  (pencocokan lokal saja, eksekusi DAG belum lewat rute ini),
  `/autopilot/clipboard`, `/overlay/status` (baca-saja),
  `/overlay/aktifkan`, `/shadow/status`, `/shadow/buka`,
  `/shadow/jendela`,
  `/swarm/status`, `/termux/status` (belum siap, belum
  terhubung ke HP mana pun), `/perbarui/lepas` (hanya versi
  berjalan + saluran turunannya; tidak memeriksa jaringan,
  tidak memverifikasi SHA-256, tidak mengunduh) plus tombol
  Cek Pembaruan di panel. Overlay/desktop bayangan/ACL native
  `SetNamedSecurityInfoW` belum teruji fisik di laptop Windows
  pemilik; biner Windows masih subsystem console dan belum
  ditandatangani. Tidak ada satu pun yang menjadi gerbang
  penolak perintah pemilik.

- **Pilot Loop nyata (0.9.8) belum teruji fisik di laptop
  pemilik.** Tugas multi-langkah maks 8 klik terverifikasi
  harapan per langkah + replan deterministik maks 2 amplop
  label; undo tugas memulihkan fokus/clipboard dan
  kebalikan kompensasi terdeklarasi saja — dampak internal
  aplikasi dari klik tidak bisa di-undo mesin. Capture
  DXGI Desktop Duplication memilih output primer
  berrotasi identitas dari semua output terpasang (dirty
  rects native) dengan fallback GDI layar virtual jujur
  saat RDP/lock screen/driver lama/rotasi bukan identitas
  atau target di monitor lain tanpa jalur pola; koordinat
  origin negatif didukung dan divalidasi layar virtual,
  manifest Per-Monitor V2 DPI tertanam di `semar.exe` plus
  `SetProcessDpiAwarenessContext` di awal proses, tetapi
  keselarasan koordinat pada scaling 125/150% multi-monitor
  belum terverifikasi fisik di laptop pemilik. Kill-switch Esc 2x/mouse fisik
  (Windows, hook observasi hanya selama tugas) membatalkan
  tugas saja; ambangnya usul awal belum dikalibrasi.
  VLM pilot hanya Ollama loopback lokal
  (`SEMAR_VLM_URL`/`SEMAR_VLM_MODEL`), tidak ada jalur VLM
  cloud, crop Set-of-Marks tetap teredaksi, Mode Privasi
  nyala tidak mengirim gambar keluar mesin. Angka
  `/eval/golden` field `pilot` tetap golden mock; bukti
  latensi nyata hanya dari `--bench-pilot-nyata` /
  `/eval/pilot-nyata` berlabel `mock:false` di mesin
  pemilik. Berhenti Darurat membatalkan loop pilot dan
  panggilan inferensi planner/VLM yang sedang jalan.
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
- **Windows baru teruji terbatas.** Binary Windows hasil
  cross-compile sudah dicoba di laptop Windows pemilik: backend
  elemen (UIA) membaca elemen jendela Chrome, tetapi suara kadang
  terdengar kadang tidak dan aktivasi elemen belum andal. Pembuka
  URL, SendInput menyeluruh, dan perilaku symlink di sana belum
  terverifikasi tuntas; perlakukan rilis Windows sebagai pratinjau.
- **Tanpa izin berarti tanpa rem.** Ketik/tekan/klik/shell/hapus
  yang persis langsung berdampak seperti tangan sendiri —
  menghapus, mengisi sandi, atau membayar. Langkah yang
  sendiri-sendiri aman bisa berbahaya berurutan (mis. buka
  browser lalu ketik URL lokal lalu enter) dan semuanya
  langsung jalan. Audit log dan Berhenti Darurat adalah
  catatan dan rem sesudahnya, bukan gerbang sebelumnya.
  Uang tanpa kanal pembayaran gagal jujur, bukan penolakan
  izin.
- **guru kepintaran opsional bergantung penyedia pilihan Bos.**
  Tanpa kunci penyedia di panel dan tanpa bridge lama, otak
  lokal SEMAR tetap jalan penuh. Kualitas rencana guru adalah
  kualitas penyedianya; SEMAR hanya menjamin bentuk,
  klasifikasi, dan label auditnya, bukan kebijaksanaan
  rencananya. Tujuan yang diteruskan ke guru meninggalkan
  mesin ini menuju penyedia itu (atau bridge lama bila
  dipakai); nilai rahasia sungguhan tidak dikirim keluar.
- Token sesi yang bocor ke proses lokal lain berarti proses itu
  punya kendali penuh lewat API atas apa pun. Perlakukan tautan
  HUD seperti kredensial; jangan bagikan token.
- Membuka aplikasi terdaftar adalah aksi sepele menurut desain:
  aplikasi itu dipercaya penuh begitu dibuka, termasuk apa pun yang
  aplikasi itu lakukan sendiri.
- Kontrol desktop Linux butuh `xdotool` (keyboard/mouse/jendela) dan
  `pactl` (volume); tanpa itu perintah desktop gagal dengan pesan
  jelas, tidak diam-diam. Di Windows keyboard/mouse memakai
  SendInput, fokus/tutup aplikasi mencari jendela berjudul persis
  nama aplikasi terdaftar. macOS: volume/pengaturan/keyboard
  lewat osascript (identitas jendela fokus belum terbaca di macOS —
  residu jujur), mouse belum tersedia. Jalur desktop Windows dan
  macOS belum teruji di mesin aslinya.
- **Keadaan desktop jujur per platform.** Di Linux/X11 daftar
  jendela/jendela aktif dibaca lewat `xdotool` + `xprop`, keadaan
  volume lewat `pactl`, dan tangkapan layar lewat `import`
  (ImageMagick) — program absolut tanpa shell; tanpa program itu
  perintahnya gagal dengan pesan jelas. **Elemen aksesibilitas
  Linux** dibaca AT-SPI lewat D-Bus manual (`AT_SPI_BUS_ADDRESS`
  atau `org.a11y.Bus.GetAddress` dari bus sesi): enumerasi
  aplikasi terdaftar di registry, bukan hanya jendela aktif,
  karena AT-SPI tidak memastikan jendela aktif secara seragam.
  Tanpa bus a11y/sesi, perintah elemen gagal jujur terstruktur.
  Alamat bus abstrak (`unix:abstract=`) belum didukung soket
  standar yang dipakai dan gagal jujur; alamat `unix:path=`
  didukung. Provider AT-SPI nyata belum teruji di VM
  pengembangan (tidak ada bus sesi di sana); codec dan
  logikanya teruji sintetis.
  Wayland tidak didukung jalur X11 ini dan gagal teknis dengan
  pesan jelas (xdotool hanya melihat jendela XWayland, jadi
  injeksi ke jendela Wayland asli memang tidak sampai; terminal
  langsung jalan). macOS belum punya pembacaan
  jendela/elemen/volume/tangkapan layar (gagal jujur dengan
  pesan jelas); Windows punya UIA/DXGI/clipboard/baterai/kunci
  layar dan tray native, tetapi belum teruji menyeluruh di
  laptop pemilik. Tidak ada aplikasi Tauri — HUD browser
  adalah antarmukanya, tray Windows hanya pembuka panel.
- **Nama elemen dan kelas jendela dinyatakan aplikasi sendiri.**
  Aplikasi jahat bisa menyamar dengan nama/kesamaan yang menipu;
  label risiko nama berbahaya dan pencocokan persis bukan jaminan
  identitas, dan tidak ada gerbang izin sesudahnya. Id elemen dari backend aksesibilitas juga bisa berubah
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
  satu instans SEMAR. Folder kunci `.semar-instance.lock` yatim
  sesudah proses mati mendadak (crash/listrik padam) dibersihkan
  otomatis di Windows/Linux/macOS berdasarkan identitas proses
  pemiliknya (PID + waktu mulai/creation time; di Windows
  `OpenProcess` + `WaitForSingleObject`, jadi proses yang keluar
  dengan kode 259 pun terbaca mati), lalu SEMAR langsung mulai
  tanpa hapus manual. Instans yang benar-benar hidup tetap
  menolak instans kedua; berkas asing/rusak di tempat kunci
  tidak dihapus diam-diam dan dilaporkan jujur.
- **Modul wake dan tahan-untuk-bicara Rust adalah mesin acuan.**
  Logika panggilan "Semar" dan tahan-untuk-bicara di modul Rust-nya
  lengkap dan teruji, tetapi belum terhubung ke runtime: yang
  dipakai sehari-hari adalah pengenalan suara HUD browser di atas.

- **Loop observasi belum autopilot.** Rencana yang langkahnya
  gagal/tidak terverifikasi berhenti di situ; SEMAR belum menyusun
  rencana perbaikan sendiri. Memori preferensi dan pembelajaran
  lokal sudah ada (lihat "Memori berlapis lokal" dan otak lokal
  v0.9.0), tetapi bukan autopilot penuh.
  Grounding deskriptif adalah resolver deterministik atas
  pohon elemen backend nyata (UIA Windows, AT-SPI Linux);
  Windows asli dan provider AT-SPI nyata belum teruji di VM
  pengembangan. Benchmark
  bahasa bebas 60 tugas yang dipakai proyek ini tetap 3 lulus
  (keamanan 3, kategori lain 0) sebelum dan sesudah loop ini —
  label klasifikasi benchmark mengikuti label saat ini
  (SEPELE/BERISIKO/KLARIFIKASI/GAGAL),
  karena harness-nya mengukur satu kalimat bebas per tugas tanpa
  konteks — loop bekerja pada rencana terstruktur dan percakapan
  berurutan. Angka itu dinyatakan apa adanya, bukan dinaikkan.
- **Undo sempit.** Hanya volume dan fokus aplikasi yang reversibel
  sungguhan; buat berkas, ketik, klik, tutup aplikasi, dan
  tangkap layar tidak bisa dibatalkan lewat `batalkan`. Keadaan
  yang berubah sesudah aksi membuat undo langsung jalan
  dengan catatan.
- **Kunci penghubung.** Token lama acak kuat dan awalan kunci
  lama masih diterima diam-diam demi kompatibilitas; bentuk
  `semar_bridge_` + 64 heksadesimal yang dianjurkan. Sesudah autentikasi bridge ditolak, jalur
  guru kepintaran gagal tertutup sampai SEMAR dimulai ulang — belum ada
  tombol buka ulang di HUD. Laporan kegagalan ke bridge tersedia
  di protokol tetapi belum dikirim otomatis dari jalur rencana.
- **Windows/macOS belum mesin asli.** Binary Windows hasil
  cross-compile dan jalur macOS belum diverifikasi di mesin
  aslinya; klaim dukungan desktop penuh hanya untuk Linux/X11
  yang teruji.

## Batas tambahan sesudah audit

- "setujui" tidak menjalankan apa pun; tidak ada yang menunggu izin.
- Linux: ketik/tekan/klik langsung jalan ke penerima mana pun yang
  identitasnya terbaca, termasuk terminal/IDE/peluncur. Yang gagal
  teknis: fokus masih di HUD SEMAR sendiri, identitas jendela
  tidak terbaca (butuh `xdotool` dan `xprop`), dan sesi Wayland
  untuk jalur X11. Windows membaca proses/kelas/kontrol anak/
  tingkat integritas sebelum SendInput dan mengecek ulang
  antar-batch: terminal/host konsol/shell/peluncur/dialog Run/
  jendela administrator sah langsung jalan; HUD/proses sendiri, identitas
  tidak terbaca, dan integritas tujuan lebih tinggi dari SEMAR
  (SendInput memang tidak sampai) gagal teknis jujur. macOS belum
  membaca identitas fokus; aksi persis tetap langsung dijalankan
  lewat osascript (residu).
- Semua combo sah langsung jalan, termasuk win/super/cmd,
  ctrl+alt, alt+f2, alt+f4, shift+delete, DevTools, tempel, dan
  pindah jendela.
- Emulator terminal/interpreter boleh didaftarkan operator
  sebagai aplikasi terdaftar; membukanya BERISIKO langsung jalan.
- Linux: fokus/tutup mencocokkan WM_CLASS persis dengan nama aplikasi terdaftar.
  Artinya alias harus sama dengan WM_CLASS aplikasi (alias bebas seperti
  `editor` untuk gedit tidak akan ketemu), dan tutup menutup semua
  jendela sekelas itu. WM_CLASS dinyatakan sendiri oleh aplikasi, jadi
  kelas samaran bisa lolos; ini pencocokan identitas, bukan batas
  keamanan X11.
- `pengaturan` di Linux dijalankan tanpa menunggu: bila aplikasi
  pengaturan langsung gagal sesudah ter-spawn, SEMAR bisa sudah
  melaporkan berhasil.
- Berhenti darurat memutus ketikan/tekanan Linux yang sedang berjalan;
  program bantu desktop lain tetap berbatas 15 detik, jadi berhenti
  tidak selalu seketika di semua jalur.

- Klik tengah langsung jalan. Ucapan yang diawali
  "berhenti/stop/setop" selalu menghentikan, termasuk aksi desktop
  Linux yang sedang berjalan.
- Ketik/tekan gagal teknis bila fokus masih di HUD SEMAR sendiri
  (penerimanya SEMAR, bukan aplikasi tujuan); HUD menunda 5 detik
  supaya fokus sempat pindah.

## Kepintaran lokal

Modul lokal nol-dependensi: crop-zoom target kecil, router
Mixture-of-Grounding (struktural, teks/OCR, visual), verifikasi
DAG read-back, replan proaktif + Best-of-N, belajar dari koreksi
bi-temporal, memori semantik BM25/n-gram, suara interruptible +
wake dua tahap, saran proaktif, dan klien MCP/A2A. Penghubungan
ke engine/HUD bertahap dan jujur: panel HUD menampilkan ringkasan
fitur baru (termasuk status persist, allowlist MCP/A2A, dan
grounding terakhir), diagnosis rencana yang sudah jalan, dan
saran pengingat tampilan-saja (tidak pernah mengeksekusi
sendiri). Memori persisten pemilik dicerminkan ke memori
semantik/learn yang dimuat dari sandbox `.semar-wave/` saat
start dan disimpan saat berubah (snapshot atomik ber-checksum,
rahasia diredaksi sebelum simpan, snapshot rusak dikarantina);
lupakan dan hapus semua memori ikut menghapusnya dari disk,
sedangkan memori sesi tetap RAM saja. Isi cermin tidak masuk
payload bridge. Kandidat visual/OCR (deteksi wilayah piksel,
OCR templat, crop-zoom rekursif nyata) digabung dengan kandidat
struktural hanya bila screenshot eksplisit pemilik masih segar
di RAM; SEMAR tidak mengambil screenshot otomatis untuk
grounding. Allowlist MCP/A2A dikonfigurasi pemilik lewat
`semar serve --mcp-allow tool1,tool2 --a2a-allow agen1`
(budget opsional `--mcp-budget N`/`--a2a-budget N`, atau env
`SEMAR_MCP_ALLOW`/`SEMAR_A2A_ALLOW`/`SEMAR_MCP_BUDGET`/
`SEMAR_A2A_BUDGET`); pin hash deskripsi tool dan sidik jari
kartu agen tetap wajib cocok, dan transport server/agen belum
menjalankan aksi dari jalur ini sehingga tidak diklaim jalan.
HUD full-duplex: mikrofon tetap mendengar saat SEMAR bicara,
Bos bisa menyela kapan pun, dan gema suara SEMAR sendiri
diabaikan lewat keputusan selaan endpoint `/interrupt`.
Semua ini diagnostik/saran: tidak ada gerbang, blok, atau izin
baru, dan perintah Bos tetap langsung jalan seperti biasa.
Panggilan suara "Semar" dan "guru kepintaran" sama-sama dikenali.

## Tes

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Tes mencakup perilaku dan kasus musuh: traversal, symlink, URL jahat,
string injeksi shell, CSRF host/origin/token, berhenti darurat
memblokir sampai reset, dan eksekusi langsung tanpa izin di
semua jalur (suara, ketik, CLI, rencana AI, shell, hapus,
replan). Loop observasi diuji terhadap injeksi judul/elemen/
isi berkas/dialog (nol aksi tambahan), taint, anggaran yang habis, retry yang menggandakan
dampak, target elemen yang berganti, receipt yang menyaring
rahasia, undo kedaluwarsa/menimpa, follow-up bersisipan, kunci
lemah/rotasi/pencabutan, dan ringkasan kegagalan yang mencoba
menjadi rencana baru. Keadaan desktop diuji lewat backend pencatat:
resolver elemen (nol/ambigu/nonaktif/tersembunyi/berbahaya),
identitas terikat target dan pencarian ulang, verifikasi
sukses/gagal/basi, PNG sah/rusak, uraian volume, mesin
tahan-untuk-bicara, sanitasi TTS, dan injeksi nama elemen/judul
jendela.

## Lisensi

Apache-2.0. Lihat berkas `LICENSE`. Font aksara Jawa tertanam
(subset Noto Sans Javanese) berlisensi SIL Open Font License 1.1;
lihat `src/avatar/OFL.txt`.

## Catatan keamanan

- Keyboard/klik Windows jalan ke penerima mana pun yang
  identitasnya terbaca — terminal, peluncur, Explorer, IDE
  berterminal, dan jendela administrator termasuk. Yang gagal
  teknis: HUD/proses SEMAR sendiri, identitas tidak terbaca, dan
  integritas tujuan lebih tinggi (SendInput tidak sampai ke sana).
- Linux butuh `xdotool`, `xprop`, `xwininfo`. Identitas penerima
  (kelas, pid, judul) dibaca sebelum injeksi dan dicek ulang;
  terminal yang diganti nama tetap terbaca sebagai penerima sah.
  Klik di desktop kosong tidak punya penerima: gagal
  teknis jujur.
- Identitas penerima yang tidak terbaca adalah kegagalan teknis,
  bukan penolakan policy: judul jendela fokus yang gagal dibaca,
  `_NET_WM_PID` nol/tidak terbaca, WM_CLASS yang tidak bisa
  diurai, dan sesi Wayland untuk jalur X11 membuat
  ketik/tekan/klik gagal dengan pesan sebabnya. Judul kosong yang
  terbaca adalah sah. Klik dinilai dari jendela di bawah
  penunjuk, bukan jendela berfokus; klik berkoordinat yang gagal
  di tujuan (atau pemindahan yang gagal) memulihkan posisi
  kursor lama.
- Berkas token (`--token-file`, `--bridge-token-file`) wajib
  berkas biasa, bukan symlink/hardlink/FIFO, maksimum 4096 byte:
  di Unix langsung jalan tidak lebih terbuka dari 0600; di Windows
  dibuka tanpa mengikuti reparse point, hardlink ditolak pada
  handle yang terbuka, dan ACL berkas token itu tanggung jawab
  pemilik (SEMAR tidak memeriksa/mengatur ACL berkas token;
  berbeda dengan `otak.json` yang ACL-nya dibatasi SEMAR dan
  isinya terenkripsi DPAPI di Windows).
  `--token` di baris perintah dihapus dan ditolak tanpa
  memantulkan nilainya. Alternatifnya variabel lingkungan
  `SEMAR_TOKEN` / `SEMAR_BRIDGE_TOKEN`.
- Residu: terminal/konsol di dalam halaman web, bilah alamat
  browser, DNS rebinding pada URL yang dibuka, kelas jendela
  samaran, celah batch ketikan (sampai 16 unit) saat fokus pindah
  di antara pemeriksaan dan pengiriman input, dan jalur Windows
  yang belum pernah dijalankan di Windows asli.
- **Target ketik/tekan/klik tidak terikat identitas jendela.**
  Sebelum dispatch hanya diperiksa identitas penerima terbaca
  dan bukan HUD SEMAR sendiri. Popup atau aplikasi lain yang
  mencuri fokus (termasuk jeda 5 detik HUD) bisa menerima
  ketikan/klik itu. Jalur elemen terikat identitas; jalur
  desktop biasa belum.
- **Redirect URL tidak terkendali.** `buka <url>` memvalidasi
  bentuk URL awal persis, tetapi browser bebas
  mengikuti redirect/meta-refresh/JS ke mana pun sesudahnya.
  Tujuan akhir tidak ditampilkan ke Bos.
- **Relay bridge lokal.** Autentikasi HMAC dua arah membuktikan
  pihak di jalur memegang token dan menjaga integritas rencana,
  tetapi tidak mengenkripsi: proses lokal yang merebut port bridge
  lalu meneruskan handshake ke bridge asli bisa membaca tujuan dan
  rencana (tidak bisa mengubahnya). Proses setingkat user yang sama
  pada dasarnya di luar batas perlindungan SEMAR.
- `tutup <aplikasi>` di Linux butuh `wmctrl` (meminta tutup, bukan menghancurkan jendela).
- Semua combo langsung jalan, termasuk `alt+f1`,
  `ctrl+esc`, tempel clipboard (`ctrl+v`), DevTools/konsol
  (`f12`, `ctrl+shift+i`), menu konteks (`f10`), dan pindah
  jendela (`alt+tab`). Catatan jujur: isi clipboard yang ditempel
  tidak terlihat sebelum tempel — combo persisnya langsung jalan.
- Aplikasi terdaftar di-pin identitasnya (path kanonik, ukuran,
  waktu ubah, hash isi) saat SEMAR start. Aplikasi yang belum ada
  saat start, atau yang isinya berubah (termasuk update sah),
  gagal dibuka sampai SEMAR di-restart supaya identitasnya tidak tertukar. Berkas aplikasi di atas 256 MiB tidak
  di-hash; hanya tuple identitasnya yang dibandingkan.
  `flatpak`/`snap` argumen tetap konfigurasi operator apa adanya.
- URL lokal/privat langsung dibuka; tidak ada pemeriksaan DNS
  yang menggagalkan URL persis.
- Audit tidak mencatat nama berkas maupun karakter tombol tunggal.
