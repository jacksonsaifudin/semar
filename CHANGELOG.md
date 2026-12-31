# Catatan perubahan

## 0.9.10-dev — belum rilis

Versi pengembangan. Belum diterbitkan sebagai rilis dan belum
teruji menyeluruh di perangkat pengguna.

- Perencana tugas ditulis ulang lebih ringkas: perintah yang
  jelas tetap dikerjakan lokal, perintah yang ambigu atau
  bertahap disusun menjadi rencana maksimal delapan langkah
  dengan observasi dan verifikasi hasil di tiap langkah, serta
  penyusunan ulang terbatas bila langkah gagal. Langkah
  berisiko yang tidak diminta pengguna tidak dijalankan.
- Jembatan Chrome baru lewat DevTools Protocol di
  `127.0.0.1`: daftar, buka, pindah, dan tutup tab; putar,
  jeda, dan layar penuh YouTube; baca dan kirim Gmail dengan
  verifikasi penerima dan keadaan akhir; serta ekstensi
  pendamping Manifest V3 untuk melihat dan mengaktifkan atau
  menonaktifkan ekstensi lain. Token ekstensi terpisah dan
  terbatas pada rutenya sendiri.
- Panel menampilkan meter tugas yang jujur: jalur pengerjaan,
  penyedia dan model yang benar-benar menjawab, jumlah
  langkah, verifikasi, dan penyusunan ulang, tanpa menampilkan
  kunci API atau isi email dan layar mentah.
- Memori larangan kini benar-benar dipakai perencana, termasuk
  varian "jangan pernah", dan koreksi yang memuat rahasia
  tersimpan dalam keadaan teredaksi.
- Keamanan: redaksi rahasia pada alasan dan ucapan diperkuat
  untuk kemunculan berulang, audio cloud hanya aktif sesudah
  pengguna menekan tombol konfirmasi, Berhenti Darurat dan
  Mode Privasi berlaku juga untuk jembatan Chrome dan
  ekstensi, dan token SEMAR tidak lagi diwariskan ke proses
  anak.
- Failover Otak AI diperbaiki: penolakan bentuk terstruktur
  dan jawaban rusak berpindah kandidat dengan benar, dan
  model yang dilaporkan panel adalah model yang menjawab.

- Buka Chrome tidak lagi berhenti di layar pemilih profil:
  Chrome diluncurkan langsung ke profil lama terakhir yang
  tercatat di Local State, dan bila layar pemilih profil
  terlanjur muncul, profil lama itu diklik lalu jendela Chrome
  diverifikasi benar-benar terbuka. Profil baru tidak dibuat
  dan data profil tidak diubah.
- Hitungan sederhana seperti rata-rata daftar angka dan
  penjumlahan kini selalu dijawab lokal, tidak lari ke guru
  atau membuka kalkulator.
- Perintah shell yang meninggalkan proses latar tidak lagi
  menggantung menunggu pipa keluaran, klik tengah didukung
  backend desktop, dan demo berjalan cepat di mesin terbebani
  (aplikasi contoh demo tidak lagi meng-hash seluruh biner
  SEMAR, dan buka aplikasi tidak hash ulang biner besar bila
  metadata berkasnya persis sama dengan saat ter-pin).
- Panel/SSE tidak lagi mengenumerasi jendela desktop tiap detik
  bila tidak ada watcher judul jendela aktif, klien SSE yang
  putus membebaskan slotnya seketika, dan Ctrl+C yang tiba
  selama penyiapan awal tetap berhenti bersih (kunci instans
  dan token sesi terhapus) alih-alih membunuh proses.

## 0.9.9 — 30 Desember 2026

- Rute sesi baru bertoken `/v099/*`: status, simpan/cari memori
  episodik, daftar/cari skill, simpan/cocok rutinitas, konfig
  suara, ringkasan teks siap dibacakan robot pria wayang,
  ringkasan pohon jendela, dan buka/tutup handle mic, dengan
  tombol **Status Subsistem** di panel. Tanpa gerbang
  konfirmasi baru dan tanpa batas laju yang memblokir pemilik;
  rute baca dan berhenti tetap terbuka saat Berhenti Darurat.
  Skill yang isinya mirip pola injeksi disimpan berlabel,
  bukan ditolak.
- Redaksi rahasia diperluas: bentuk `OTP:`/`PIN:`, `password =`,
  `kata sandi`, kunci awan, parameter URL, kredensial di URL,
  dan nomor kartu berkelompok kini tersensor sebelum disimpan,
  dikembalikan, atau dibacakan. Langkah rutinitas tersimpan
  selalu terredaksi, rutinitas tanpa langkah ditolak jujur,
  negasi kolokial (nggak/ga/jgn) dikenali, kunci JSON duplikat
  dan field bertipe salah ditolak, dan klaim sumber
  terverifikasi dari body permintaan tidak dipercaya.
- Suara wanita disaring keras di HUD dan TTS sistem: SEMAR
  hanya memakai suara pria; bila tidak ada suara pria, HUD
  menampilkan subtitle + status jujur dan TTS sistem gagal
  jujur, tidak memakai suara wanita. Daftar model gratis
  panel dibersihkan dari nama yang belum terbukti ada di
  penyedianya, dan parameter usaha khusus model generasi
  baru tidak lagi dikirim ke model bawaan lama yang tidak
  mengenalnya.
- Status dinyatakan apa adanya: `/overlay/status` baca-saja,
  `/termux/status` belum siap dan belum terhubung,
  `/perbarui/lepas` hanya melaporkan versi berjalan + saluran
  turunannya (tidak memeriksa jaringan, tidak memverifikasi
  SHA-256, tidak mengunduh), dan barge-in dinyatakan sebagai
  permintaan, bukan sudah diaktifkan.
- Residu jujur: gerbang vision pilot, streaming mic ke
  transkrip, pemutaran PCM, dan eksekusi rutinitas belum
  terhubung ke loop utama — rute di atas baru status +
  penyimpanan sesi, dan statusnya menyatakan itu
  (`vision_terhubung`/`playback_terhubung`/
  `rutinitas_dieksekusi` false). Tangkapan mic masih blok
  tunggal sinkron, belum ada pembatal gema (AEC), dan
  memori/rutinitas/skill sesi ini masih di RAM (hilang saat
  restart). Suara tetap satu-satunya robot pria wayang dari
  jalur TTS utama.

## 0.9.8 — 30 Desember 2026

- Koreksi nama model bawaan: nama yang tertulis pada catatan
  0.8.1/0.8.2 untuk beberapa penyedia ternyata tidak ada di
  penyedianya, jadi sambungan gagal walau kuncinya benar.
  Bawaan sekarang memakai nama yang benar-benar tersedia,
  pilihan model gratis bisa dipilih dari daftar di panel, dan
  kegagalan 404/429/timeout berpindah otomatis ke model
  gratis berikutnya dari penyedia yang sama.

- Wiring subsistem v0.9.8 ke HUD (`v098_wiring.rs`): rute POST
  bertoken sesi yang sama dengan rute lain — `/v098/status`,
  `/workflow/cocok` (pencocokan intent lokal 0 token; eksekusi
  DAG belum lewat rute ini), `/autopilot/clipboard` (rahasia
  disensor dari ringkasan), `/overlay/status` +
  `/overlay/aktifkan` (jendela overlay wayang native di thread
  khusus pemiliknya), `/shadow/status`, `/shadow/buka`, `/shadow/jendela`
  (desktop bayangan terisolasi), `/swarm/status`,
  `/termux/status` (modul siap, belum terhubung ke HP mana
  pun), dan `/perbarui/lepas` (cek kesiapan saja, tidak
  mengunduh/memasang sendiri) dengan tombol **Cek Pembaruan**
  dan **Status Subsistem v0.9.8** di panel. Tanpa gerbang
  konfirmasi baru: aturan tanpa BLOCK/izin untuk pemilik tetap
  mutlak. ACL berkas kunci Windows kini jalur native
  `SetNamedSecurityInfoW` (DACL hanya SID pengguna saat ini,
  warisan diputus) dengan fallback icacls; kegagalan ACL tidak
  membatalkan simpan. Residu jujur: overlay/shadow/ACL native
  belum teruji fisik di laptop Windows pemilik, suara HUD
  tetap Web Speech browser + polling `cekOtak` berkala, biner
  Windows masih subsystem console dan belum ditandatangani.

- Suara SEMAR diperbaiki jadi robot pria wayang Semar, bukan
  perempuan: pemilih suara HUD/SAPI mengutamakan suara pria
  Indonesia (Andika/Ardi) dan menghindari Gadis/Google Bahasa
  Indonesia, HUD pitch 0,1 rate 0,72, TTS sistem 115 kata/menit
  nada 5, SAPI prosody `pitch='x-low' rate='-30%'`.
- SEMAR membacakan rincian jawaban di layar utuh (semua baris,
  termasuk kegagalan, klarifikasi, daftar, isi yang diminta,
  hasil rencana guru, dan isi pengingat), bukan cuma bilang
  rinciannya di layar. Kata berbentuk rahasia (token, kata
  sandi, OTP, URL, path) tetap diganti "disembunyikan".
- Suara normal dihapus total: pemilih profil suara HUD dan
  `--suara normal`/`SEMAR_SUARA=normal` tidak ada lagi, SEMAR
  hanya bersuara robot pria wayang Semar.

- Kesadaran DPI Windows Per-Monitor V2: `semar.manifest`
  tertanam ke `semar.exe` lewat `build.rs`, ditambah
  `SetProcessDpiAwarenessContext` di awal `main`, dan Control
  Flow Guard + CRT statis lewat `.cargo/config.toml`, supaya
  koordinat DXGI/UIA/SendInput tidak bergeser pada scaling
  125%/150%/200%.
- Kunci API `otak.json` di Windows kini terenkripsi DPAPI
  per-pengguna (`CryptProtectData`, format bungkus terdeteksi)
  dengan ACL pengguna tetap dibatasi sebelum rename; berkas
  plaintext lama tetap terbaca dan dimigrasi otomatis saat
  dimuat. Linux tetap izin 0600.
- Gerbang suara opt-in pemilik: bawaan Bebas persis seperti
  sebelumnya (suara siapa pun jalan, tanpa BLOCK/izin);
  `SEMAR_VOICE_GATE=terkunci` membuat perintah suara wajib
  cocok sidik suara terdaftar. Teks dan berhenti darurat tidak
  pernah digerbang.
- Tray native Windows (`Shell_NotifyIconW`, menu klik-kanan)
  plus hotkey global Ctrl+Alt+S membuka panel, di thread
  terpisah; gagal jujur tanpa crash, kill-switch Esc 2x tetap.
- HUD real-time lewat SSE `GET /events` (tiket sekali pakai
  dari POST bertoken, token sesi tidak masuk URL) menggantikan
  interval `pollPanel`/`segarkanStatus`; polling `/poll` hanya
  cadangan saat SSE putus, waveform `requestAnimationFrame`.
- Kunci instans sesudah crash: keadaan proses Windows kini
  juga memakai `WaitForSingleObject`, jadi pemilik kunci yang
  keluar dengan kode 259 (sama dengan STILL_ACTIVE) terbaca
  mati dan kunci yatim dibersihkan otomatis tanpa hapus manual.
- Router model EWMA + circuit breaker tersambung ke failover:
  urutan kandidat mengutamakan yang sehat tercepat, kandidat
  gagal 3x beruntun istirahat 10 menit di urutan terakhir
  (tidak dibuang); kunci salah/abort tidak menghukum model.
- Enam belas modul perpustakaan baru terkompilasi + teruji unit:
  pipeline fase 2 (wake word, distilasi skill, loop debug mandiri,
  broker SSE), sidecar transkrip lokal, orkestrator VRAM, detektor
  perangkat keras, pemeriksa pembaruan (SemVer + verifikasi
  SHA-256 + URL rilis resmi), jembatan Termux ber-HMAC, tray/hotkey
  Windows, overlay wayang, desktop bayangan, autopilot proaktif,
  swarm lokal, dan penyusun alur kerja. Yang tersambung ke jalur
  utama hanya yang aman: `semar hw-info` (info perangkat keras +
  profil disarankan) dan `semar cek-update <versi>` (banding versi
  saja, tidak mengunduh apa pun). Sisanya belum di-wiring ke loop
  utama — terutama tidak ada gerbang baru yang menolak pemilik:
  aturan tanpa BLOCK/izin tetap mutlak, modul berkonfirmasi hanya
  model perpustakaan. `build.rs` kini juga menanam manifest DPI
  pada target GNU lewat windres; jalur MSVC tidak berubah.

- Model bawaan gratisan + failover otomatis: bawaan
  Gemini `gemini-2.5-flash-lite`, OpenRouter
  `openrouter/free` (bukan `openrouter/auto` berbayar),
  Cerebras `gpt-oss-120b` (lama mati), Groq
  `openai/gpt-oss-120b`. Panel punya dropdown model
  gratis per penyedia (ketik manual tetap bisa);
  penyedia tanpa gratisan permanen (OpenAI, Claude,
  Together, DeepSeek, xAI) ditandai jujur. Bila model
  kena 404/429/5xx/timeout, SEMAR otomatis pindah ke
  model gratis berikutnya penyedia yang sama dalam
  deadline yang sama; kunci salah (401) tidak diulang.
  Rencana guru yang sukses terverifikasi penuh tetap
  didistilasi ke otak lokal (skill cache), jadi tugas
  serupa berikutnya jalan tanpa API.

- Model bawaan Groq diganti `llama-3.3-70b-versatile`
  (dimatikan Groq 16 Agustus 2026 untuk tier
  gratis/developer, balas 404) menjadi pengganti resmi
  `openai/gpt-oss-120b`. Konfigurasi tersimpan yang masih
  memakai nama lama Groq yang sudah mati
  (`llama-3.3-70b-versatile`, `llama-3.1-8b-instant`,
  `groq/compound`, `groq/compound-mini`,
  `qwen/qwen3.6-27b`) dimigrasikan otomatis ke pengganti
  resminya saat dimuat/dites/disimpan.

- Preset Cloudflare Workers AI di Upgrade kepintaran:
  endpoint OpenAI-compatible per akun
  (`api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1`),
  model bawaan `@cf/meta/llama-3.3-70b-instruct-fp8-fast`,
  kolom Account ID tersendiri di panel (wajib, tervalidasi
  ketat sebelum disubstitusi ke URL; tempel URL penuh pun
  id-nya diambil). Account ID ikut tersimpan lokal bersama
  konfigurasi penyedia.

- Sidecar llama-server otomatis: bila folder `runtime/` di
  sebelah semar(.exe) berisi `llama-server(.exe)` + model
  `.gguf` (atau di `runtime/models/`), SEMAR menyalakannya
  di 127.0.0.1:18080 saat mulai, memakainya sebagai guru
  lokal sesi itu bila belum ada penyedia lain terpasang
  (konfigurasi tersimpan tidak ditimpa), dan mematikannya
  bersih saat tutup. Tanpa runtime/model SEMAR tetap jalan
  dan menyatakan apa yang kurang; SEMAR tidak mengunduh
  model. `SEMAR_NO_SIDECAR=1` mematikan.

- Tes sambungan penyedia AI: batas membuka sambungan curl
  naik 5 -> 10 detik dan timeout sambungan diulang sekali
  (belum ada permintaan terkirim). Pesan galat membedakan
  timeout sambungan dari timeout total dan menyebut angka
  yang benar-benar terjadi dari curl, bukan selalu 16 detik.


## 0.9.7 — 29 Desember 2026

- Pilot multi-langkah: `/pilot/mulai` menerima field
  `langkah` (array objek ketat maks 8: tujuan, target,
  harapan wilayah_berubah/target_hilang/label_muncul/
  sinyal_berubah, kebalikan, alternatif) selain bentuk
  lama tujuan/target satu langkah. Orkestrator Plan ->
  Act -> Verify -> Replan: harapan semantik per langkah
  dikonfirmasi tangkapan kedua, klik terverifikasi wilayah
  tetapi harapan tidak berlaku = langkah gagal (bukan
  lanjut membabi buta), replan deterministik maks 2
  (ulangi sekali, lalu label alternatif) hanya label
  amplop rencana asli, maks 12 klik, deadline tugas,
  perintah lain yang menyela di antara langkah
  menghentikan tugas. Status pilot membawa langkah/total/
  id tugas; pilot dan benchmark saling eksklusif.
- Undo tugas: checkpoint klik pilot bergrup tugas dengan
  snapshot fokus + clipboard awal langkah. Perintah
  "batalkan tugas terakhir" mengklik kebalikan kompensasi
  terdeklarasi urutan terbalik terverifikasi, lalu
  memulihkan fokus/clipboard; langkah tanpa kebalikan
  dilaporkan tidak terpulihkan (dampak internal aplikasi
  dari klik jujur tidak bisa di-undo mesin). Selingan aksi
  lain di atas grup menolak undo tugas.
- Kill-switch tugas pilot (Windows): Esc 2x fisik, klik
  mouse fisik, atau gerakan mouse besar (>=350 px/600 ms)
  selama tugas berjalan membatalkan tugas saja lewat hook
  observasi WH_KEYBOARD_LL + WH_MOUSE_LL — bukan Berhenti
  Darurat penuh, jadi undo tugas tetap hidup. Esc tidak
  pernah ditelan, input sintetis SEMAR dikenali dari flag
  injected + penanda dwExtraInfo + posisi kursor yang
  diharapkan. Di luar Windows status melaporkan
  kill-switch tidak tersedia.
- Multi-monitor: koordinat klik/gerak i32 ujung-ke-ujung
  (parser menerima negatif -16384..=16384, validasi layar
  virtual, xdotool `--`), DXGI memilih output primer
  berrotasi identitas dari semua output terpasang,
  geometri tangkapan eksplisit (perubahan geometri
  membatalkan verifikasi menggantung), kandidat di luar
  tangkapan tanpa jalur pola pindah capture layar virtual
  GDI dan diamati ulang. Cooldown pilot tidak lagi menunda
  palsu karena klik sintetis sendiri (tick input mentah).
- Konversi suhu titik vs selisih: penanda perubahan
  (naik/turun/selisih/...) mengikat angka menjadi interval
  tanpa geseran +32/273,15; "X derajat di bawah nol" titik
  negatif; titik di bawah nol mutlak ditolak.
- Koreksi uji musuh sebelum rilis: patch replan menolak
  label alternatif/kebalikan di luar amplop, gagal
  verifikasi sesudah klik tidak di-replan (tidak ada klik
  ulang), parser langkah menolak alias dobel dan label
  berkode kontrol, eviksi/kedaluwarsa checkpoint membuang
  grup lama utuh (undo tidak mengklaim separuh grup),
  kill-switch tahan koordinat ekstrem dan lepas Esc
  bersama Alt, konversi suhu konsisten tandanya dan
  skala sumbernya, tes panel mengikuti label mikrofon
  nyata (AKTIF/OFF).
- Koreksi audit v0.9.7: abort Berhenti Darurat/kill-switch
  di tengah kompensasi undo juga melewati fase snapshot
  fokus/clipboard; sisa grup checkpoint kedaluwarsa di
  bawah grup teratas dibuang utuh; selaan perintah lain di
  tengah langkah terdeteksi (penanda hanya digeser aksi
  luar tugas); arah suhu "ke <tujuan> dari <sumber>" tidak
  terbalik; amplop replan memuat kebalikan asli; pemicu
  kill-switch pertama tidak ditimpa; posisi kursor
  diharapkan dikemas satu atomic; pegangan adapter DXGI
  berpindah lewat Option/take (panic-safe); retry undo
  membedakan kompensasi selesai dari tanpa kebalikan.
- Residu jujur: perilaku Windows di atas (DXGI output
  primer, hook kill-switch, DPI scaling multi-monitor,
  latensi VLM) belum teruji fisik di laptop pemilik;
  replan patch model belum disambung (deterministik saja);
  duplikasi semua output + komposit ditunda.

## 0.9.6 — 29 Desember 2026

- Pilot Loop nyata end-to-end: `MesinPilot` + `KlienVlm`
  tersambung eksekutor sungguhan lewat rute `/pilot/mulai`
  dan `/pilot/status`. Kandidat UIA/DOM cukup yakin diklik
  jalur cepat (aktivasi pola UIA tanpa fokus dulu, DOM CDP
  terverifikasi identitas); bila buntu, crop wilayah
  berubah maks 512 px + Set-of-Marks teredaksi ditanyakan
  ke VLM Ollama loopback saja. Klik lewat jalur aksi SEMAR
  yang sudah ada sehingga checkpoint/undo/audit/receipt
  ikut; hasil klik diverifikasi dari perubahan layar di
  sekitar target. Cooldown input pemilik
  (`GetLastInputInfo`) menunda loop, FaseKerja HUD
  mengikuti fase pilot, Berhenti Darurat memutus loop dan
  inferensi seketika.
- Capture DXGI Desktop Duplication (Windows): dirty rects
  native dari OS, staging texture D3D11, fallback GDI jujur
  saat RDP/lock screen/driver lama/rotasi bukan identitas/
  access lost yang gagal dibuat ulang. FFI COM terisolasi
  di `src/dxgi.rs`, terdaftar inventaris unsafe.
- Benchmark VLM lokal nyata berlabel `mock:false`:
  `semar --bench-pilot-nyata [--sampel N] [model...]` dan
  rute `/eval/pilot-nyata`, dengan warm-up `keep_alive`,
  `num_predict` terjepit 48-64, crop 512, p50/p95 per
  tahap, dan perbandingan model (mis. qwen2.5vl:3b vs 7b).
  Tanpa Ollama/layar hasilnya galat jujur; tidak ada klaim
  latensi <2 detik sebelum terukur di laptop pemilik.
- README dwibahasa (Indonesia + English ringkas) dan
  panduan Ollama lokal 1 menit.
- Pengerasan verifikasi pilot: "target hilang" hanya bukti
  bila kandidat UIA/DOM ada sebelum klik jalur cepat (klik
  VLM meleset di layar diam tidak lagi dinyatakan selesai);
  klik DOM diverifikasi perubahan sinyal DOM/UIA, bukan
  rect viewport; label kembar seri/dekat (mis. dua tombol
  "Hapus") tidak diklik jalur cepat diam-diam, melainkan
  jatuh ke VLM crop; frame DXGI baru ber-dirty kosong jatuh
  ke diff piksel nyata; warm-up VLM memakai `--max-time`
  curl 130 detik di atas watchdog 120 detiknya; benchmark
  mengukur capture+diff tiap sampel dan single-flight;
  `/pilot/mulai` menjawab 400 untuk tujuan kosong dan 409
  bila pilot lain berjalan.
- Residu jujur: DXGI satu output primer, belum teruji di
  laptop pemilik (termasuk latensi capture/VLM nyata);
  klik koordinat monitor berorigin negatif belum didukung;
  video demo menunggu jalur generate pemilik.

## 0.9.5 — 29 Desember 2026

- Pilot Loop Diff-Based Hybrid: diff blok dirty-rect dari
  capture yang ada (belum DXGI) digabung sinyal perubahan
  UIA/DOM, mesin loop dengan tunggu loading ber-backoff,
  circuit breaker tanpa progres, cooldown saat pengguna
  aktif, dan batas iterasi. Kandidat UIA/DOM cukup yakin
  jalan tanpa VLM; bila buntu hanya wilayah berubah yang
  dipotong (crop + Set-of-Marks teredaksi, sisi terpanjang
  512-672) dan ditanyakan ke VLM Ollama loopback lokal saja
  (`SEMAR_VLM_URL`/`SEMAR_VLM_MODEL`) — tidak ada jalur VLM
  cloud, jadi Mode Privasi nyala pun gambar tidak keluar
  mesin. Jawaban VLM divalidasi ketat (mark dikenal,
  koordinat di dalam crop, keyakinan cukup) atau fallback
  jujur. Laporan latensi per tahap + golden pilot mock ikut
  di `/eval/golden` (field `pilot`, dilabeli mock).
- Inferensi abortable: Berhenti Darurat membatalkan
  panggilan planner/VLM yang sedang jalan (proses curl
  dibunuh), bukan hanya memblokir aksi berikutnya.
- Perbaikan residu: berhenti lewat jalur lokal
  `/muse`/`/mandor` mematikan layanan latar sama seperti
  `/command`; `/stop` memicu Berhenti Darurat engine sebelum
  layanan latar dimatikan; domain manifest bentuk `0X...`
  ditolak sama seperti `0x...`; kebalikan rename campuran
  absolut/relatif tidak ter-resolve dan dilaporkan jujur
  tidak bisa dipulihkan.
- Hitung Bahasa Indonesia: satuan kecepatan (kilometer per
  jam, mil per jam/mph, knot, meter per detik dan bentuk
  garis miringnya, faktor eksak) dan suhu Kelvin, termasuk
  suhu negatif; tambah/kurang sekelompok kecepatan ikut
  bekerja.
- Residu jujur: DXGI Desktop Duplication belum ada (diff
  blok dari capture yang ada), VLM nyata belum teruji di
  laptop pemilik, angka latensi golden adalah mock, pilot
  belum tersambung loop eksekusi klik engine.

## 0.9.4 — 28 Desember 2026

- Pilar fokus-bebas + penyembuhan diri: aktivasi/ketik
  elemen pattern-first tanpa mencuri fokus (Invoke/
  SelectionItem/Toggle, ValuePattern), cadangan jalur
  biasa hanya untuk galat pra-aksi terbukti (kegagalan
  ambigu tidak pernah diulang jadi aksi ganda), saran
  perbaikan selector dari snapshot segar + Set-of-Marks
  saat ikatan elemen gagal (tidak dijalankan otomatis),
  skill berselector berkeyakinan meluruh yang tersimpan
  lokal, konteks browser terisolasi di tab latar dengan
  pagar URL publik, dan probe desktop virtual Windows
  baca-saja.
- Pilar transaksional + konsolidasi: checkpoint ringan
  sebelum aksi mengubah keadaan, verifikasi
  post-condition, "batalkan langkah terakhir" dengan
  rencana pulih terverifikasi, serta konsolidasi memori
  idle (preferensi/kebiasaan dari episode terverifikasi,
  indeks hybrid) yang tidak menimpa titipan pemilik.
- Pilar daemon + kapabilitas + companion: daemon
  peristiwa dengan anggaran interupsi dan kartu
  persiapan diam, manifest kapabilitas MCP/skill yang
  ditegakkan sebelum panggilan/putaran (manifest skill
  terdaftar membatalkan putaran ajaran sebelum langkah
  pertama bila token URL/path di luar manifest), remote
  companion LAN/Tailscale berpairing, dan golden eval
  routing/UIA/CDP/injeksi.
- Hitung majemuk Bahasa Indonesia: akar sebagai awalan
  unari berderajat, pecahan kata ("tiga perempat"),
  postfiks kuadrat, konversi satuan berpecahan; "per
  hari/per orang" tidak jadi pecahan palsu.
- Residu jujur: enumerasi UIA masih jendela foreground,
  konteks terisolasi dan desktop virtual belum teruji
  di Chrome/laptop pemilik, ValuePattern masih meminta
  SetFocus di jendela yang sama.

## 0.9.3 — 28 Desember 2026

- Delapan lompatan fase 4: (1) pohon elemen semantik UIA
  Windows dari elemen datar COM yang sudah ada; (2) shadow
  workspace CDP tab latar tanpa merebut fokus; (3) Mode
  Ajari di panel: rekam aksi jadi skill berparameter lokal,
  putar ulang terverifikasi per langkah; (4) SLM lokal
  zero-setup: deteksi RAM/GPU, rencana unduh llama.cpp+model
  kecil sekali klik dari katalog ber-hash terpin, di luar
  paket inti dan tidak pernah dipaksa; (5) MCP host katalog
  konektor stdio + Streamable HTTP dengan allowlist, budget,
  dan pin hash deskripsi tool, API/MCP didahulukan atas GUI;
  (6) barge-in suara ke loop replan dengan anti-gema lama
  utuh, stop/cancel tembus; (7) watcher lokal
  berkas/jadwal/jendela, aksi permanen otonom ditahan untuk
  pemilik; (8) eval harness Indonesia 383 skenario headless
  (`semar eval-indonesia`, berkas `eval/skenario-indonesia.jsonl`)
  mengukur sukses/latensi/replan/bocor privasi. Residu jujur:
  jalur COM UIA, tab latar Chrome nyata, suara/mikrofon
  nyata, dan unduhan SLM nyata belum teruji di laptop pemilik.

- Otak lokal bertambah lapis klasifikasi intent sendiri
  (TF-IDF + regresi logistik terkuantisasi, model sparse
  tertanam sekitar 147 KB, tanpa API): hanya dipakai sesudah
  pola perintah dan bank contoh gagal, hanya bila sangat
  yakin (keyakinan dan margin tinggi; intent berisiko lebih
  tinggi lagi), dan slot wajibnya tetap diisi dari kalimat
  Bos secara simbolik. Di bawah ambang itu SEMAR menjawab
  jujur atau memakai guru opsional seperti sebelumnya.
  Keputusan klasifikasi tercatat di audit log.
- Memori episodik lokal: perintah Bos yang terverifikasi
  dicatat termasker (maks 8.192 episode/2 MiB/90 hari,
  rahasia ditolak, tidak pernah dikirim ke guru), untuk
  rujukan "ulangi yang tadi", preferensi slot opsional
  sesudah lima keberhasilan yang sama, dan contoh negatif.
  "Lupakan episode terakhir" menghapusnya fisik.
- Perencana multi-langkah: tujuan majemuk dipecah, tiap
  langkah diverifikasi mesin, dan kegagalan satu langkah
  menghentikan rencana dengan laporan jujur.
- Bank contoh dan pengetahuan lokal diperluas, terutama
  antitesis yang sering tertukar (ganti nama vs hapus,
  volume naik vs turun, nyala vs mati, negasi).

## 0.9.2 — 28 Desember 2026

- Tangan dan mata lebih teliti: fokus/tutup aplikasi Windows
  mencocokkan nama proses dan potongan judul jendela,
  clipboard baca/tulis dan kunci layar Windows, status
  baterai, tombol media, gerakan mouse bertahap dengan
  verifikasi kursor tiba sebelum klik.
- Membaca layar cermat: "bacakan layar" menyebut aplikasi
  aktif, judul jendela, elemen utama, dan teks OCR persis
  dari yang terbaca; bagian yang tidak terbaca dikatakan
  apa adanya, rahasia diredaksi.
- Browser mode kendali: sambung otomatis ke tab Chrome/Edge
  lewat CDP loopback, cari dan ketik di Chrome dari otak
  lokal, pintasan keyboard Bahasa Indonesia
  (salin/tempel/simpan/pilih semua), alarm jam Indonesia
  termasuk "setengah 8" dan alarm relatif.
- Penyedia upgrade kepintaran: preset NVIDIA, Gemini,
  OpenAI, Claude, OpenRouter, Groq, Cerebras, Together,
  DeepSeek, Mistral, xAI, lokal (Ollama/llama.cpp/LM Studio
  di 127.0.0.1, tetap jalan saat Mode Privasi), dan kustom
  OpenAI/Anthropic-compatible dengan base URL sendiri.
- Pencarian web tanpa membuka Chrome (opsional, kunci
  TinyFish/Keenable sendiri di panel): "cari/riset/berita"
  dijawab di panel/suara dengan tautan sumber; Mode Privasi
  mematikan pencarian keluar.

## 0.9.1 — 28 Desember 2026

- Anti-gema suara sendiri: mikrofon dijeda selama SEMAR
  bicara dan 1,5 detik sesudahnya; hanya kata
  berhenti/batalkan yang boleh menyela. Transkrip yang sama,
  potongan, atau salah dengar dekat dari ucapan SEMAR sendiri
  (mis. "belum jalan bos") dibuang dan tidak masuk lagi
  sebagai perintah, termasuk ekor gema yang tiba terlambat
  dari pengenalan suara.

## 0.9.0 — 27 Desember 2026

- Otak lokal: SEMAR kini menafsirkan Bahasa Indonesia bebas
  sendiri tanpa API/kunci/jaringan. Parafrase dan bahasa
  sehari-hari perintah katalog ("bukain chrome dong", "suaranya
  kekencangan", "layarnya kegelapan"), slot aplikasi/angka/
  teks/kueri, perintah berurutan ("buka chrome lalu kecilkan
  suara"), dan tujuan multi-langkah bertemplat (siapkan buat
  kerja, mode fokus, mode santai/nonton, sebelum tidur, mulai
  hari) dijalankan lokal sesudah validasi rencana yang sama.
- Hitungan lokal: aritmetika, persen, akar, angka kata Bahasa
  Indonesia ("lima belas persen dari dua juta"), dan konversi
  satuan umum. Tanya-jawab dasar dari basis pengetahuan lokal
  terkurasi; di luar basis, SEMAR mengaku belum tahu, tidak
  mengarang. Tulisan pendek lokal: surat izin, daftar belanja,
  draf pesan, pantun sederhana.
- Belajar: "kalau kubilang X maksudnya Y" dan koreksi "bukan
  itu, maksudku Y" langsung jadi aturan yang dipakai. Rencana
  guru kepintaran yang berhasil dijalankan didistilasi jadi
  contoh lokal (slot aplikasi/angka digeneralisasi, rahasia
  tidak pernah disimpan), jadi kalimat serupa berikutnya
  dikerjakan otak lokal tanpa guru.
- API key kini murni upgrade kepintaran opsional: panel
  melabelinya begitu, jawaban menyebut sumbernya (lokal/guru),
  dan tanpa kunci SEMAR menjawab jujur dari otak lokal beserta
  bentuk terdekat yang ia bisa — bukan lagi menyuruh memasang
  kunci sebagai jawaban pertama.
- Benchmark offline otak lokal 358 tugas (1-langkah,
  multi-langkah, konteks/koreksi, hitung, tanya-jawab,
  menulis, belajar dari guru, ambiguitas aman) berjalan tanpa
  jaringan di `tests/otak_lokal_benchmark.rs`.

## 0.8.2 — 27 Desember 2026

- Suara tidak lagi gagal diam-diam: watchdog 2 detik bila mesin
  suara browser tidak mulai (cancel, status "Suara tidak bunyi"
  di layar, perintah berikutnya tidak tertelan), status jujur
  yang sama pada setiap galat suara termasuk yang tiba lambat,
  dan ucapan panjang dibacakan utuh per potongan 180 karakter
  tanpa ekor terbuang.
- Mode privasi nyala memutus mikrofon cloud seketika
  (abort sesi pengenalan suara) dengan indikator jujur; elemen
  keterangan privasi suara tampil nyata di panel, termasuk
  pemberitahuan audio dikirim ke layanan browser pada mode
  cloud. Berhenti lewat suara mengubah panel ke berhenti dan
  mematikan mikrofon. Indikator/tombol/avatar "dengar" hanya
  sesudah audio benar-benar masuk; backoff mikrofon tidak
  ditimpa akhir sesi dan hanya direset hasil nyata; akhir sesi
  lama tidak mengubah sesi baru.
- Model bawaan diperbarui mengikuti penyedia: Claude
  `claude-sonnet-5-6` (thinking selalu nyala, effort low, tanpa
  parameter sampling), Gemini `gemini-3.5-flash-lite`
  (pengganti resmi 2.5 Flash yang dialihkan diam-diam; tanpa
  sampling/thinking_budget), OpenAI `gpt-6-luna`
  (reasoning_effort none, max_completion_tokens, tanpa stop;
  4o-mini berhenti 14 Januari 2027), NVIDIA tetap
  `qwen/qwen4-35b-a3b`. Tes sambungan kini memanggil model
  terpilih dengan batas token kecil, bukan hanya daftar model,
  jadi model yang tidak tersedia untuk kunci itu ketahuan
  sebagai 404 jujur saat tes. Model tersimpan pilihan sendiri
  tidak ditimpa; kosongkan kolom model lalu Simpan untuk
  pindah ke bawaan baru.
- Panel tidak lagi mengaku membatalkan: batas tunggu panel
  100 detik selaras deadline server 85 detik (rencana 25 +
  eksekusi 60), dan perintah/tujuan yang sama yang masih
  berjalan ditolak server sebagai dobel, bukan dijalankan dua
  kali saat Bos mengulang.
- Sinonim perintah lokal baru: status laptop, jam, hari apa
  ini, volume/berapa volume, kecilkan/besarkan volume-suara,
  naikkan suara, matikan suara, baterai/berapa/sisa baterai,
  ulang/coba ulangi, bisa buka chrome, nyalakan chrome;
  partikel sih/nih/sekarang diterima pada perintah lokal.
- Keamanan: curl memakai `-q` sebagai argumen pertama
  (mengabaikan ~/.curlrc), timeout curl dilaporkan sebagai
  timeout, token sesi tidak lagi masuk argumen proses pembuka
  browser (berkas pengalih sementara berizin 0600/ACL
  pengguna), dan penyimpanan kunci anti-symlink
  (create_new nama acak).
- Permukaan pengguna dibersihkan dari nama lama: flag bridge
  menjadi `--bridge-url`/`--bridge-token-file`, subcommand
  `semar otak`, kata panggil hanya "Semar". Nama lama tetap
  diterima diam-diam demi kompatibilitas.

## 0.8.1 — 27 Desember 2026

- Suara robot bunyi lagi: panel ringkas v0.8.0 membuang
  penugasan keadaan privasi dari server sehingga suara dan
  mikrofon cloud selalu ditolak diam-diam. Keadaan privasi
  kini dibaca dari server sebelum apa pun; tanpa suara
  Indonesia lokal, suara bawaan browser dipakai (robot dari
  nada/tempo), mulut avatar dan subtitle tetap sinkron, dan
  bila suara memang tidak bisa bunyi statusnya jujur di layar.
- Mikrofon always-on kembali: menyala sendiri saat panel
  dibuka sesudah izin sekali (izin tersimpan), indikator
  Mikrofon ON, dengar terus kata panggil "Semar", hidup lagi
  sendiri sesudah SEMAR bicara, sesudah galat, dan saat tab
  kembali fokus. Tombol mikrofon hanya matikan/nyalakan
  manual dan pilihannya tersimpan.
- Otak AI lebih cepat dan tidak menggantung: pengakuan
  "Siap, Bos" seketika (suara, subtitle, status detik
  berjalan), prompt rencana padat, batas token rencana
  1200→500 dan patch 800→400, mode berpikir panjang
  dimatikan pada model yang mendukung, curl dibatasi
  sambung 5 detik/total 16 detik (sebelumnya 90 detik),
  panggilan rencana berbatas total 25 detik dengan watchdog
  pembatal, timeout tidak diulang, dan panel menyerah jujur
  pada 45 detik sambil menawarkan coba lagi. SEMAR tidak
  lagi diam tanpa status.
- Perintah lokal sederhana tidak bergantung Otak AI/internet:
  "cek status", "jam berapa", "cek volume", "baterai berapa",
  "berhenti dong", "ulangi dong" dan varian sopan/typo ringan
  aplikasi dikenal dijawab lokal seketika bersuara. Pesan
  galat penyedia menyebut sebab sebenarnya (kode HTTP, kode
  keluar curl, timeout sekian detik, rincian penyedia), bukan
  "periksa internet" membabi buta; balasan model berpikir
  yang hanya berisi reasoning tetap dipakai.
- Favicon SEMAR terpasang (konsol browser bersih dari 404);
  indikator Mikrofon ON hanya saat pengenalan suara benar
  mendengar, OFF jujur beserta sebabnya di status.
- Model bawaan NVIDIA diganti dari `z-ai/glm-5.3-flash` ke
  `qwen/qwen4-35b-a3b`. Uji live 27 Desember 2026 (prompt
  satu kata): Qwen menjawab HTTP 200 dalam 3.580 ms,
  `nemotron-3.5-lightning` 6.525 ms, sedangkan GLM timeout
  pada 35.070 ms. Mode berpikir panjang tetap dimatikan
  (`enable_thinking=false`) untuk model bawaan baru. Model
  yang sudah tersimpan pilihan sendiri tidak ditimpa; untuk
  pindah ke bawaan baru kosongkan kolom model lalu Simpan.
- Galat HTTP 400/404 dari penyedia tidak lagi diulang sia-sia:
  keputusan mengulang balasan kosong kini memakai penanda
  terstruktur, bukan substring kata "kosong" yang ikut cocok
  dengan frasa "kosongkan kolom model" pada pesan 400/404.
  POST rencana untuk 400/404 tepat satu kali; balasan kosong
  sungguhan tetap diminta ulang tepat sekali.

## 0.8.0 — 26 Desember 2026

- Mudah dan anti-gagal: klik dua kali `semar.exe` (atau `semar`
  tanpa argumen) langsung jalan — sandbox bawaan di folder rumah
  pengguna, panel terbuka sendiri di browser bawaan, token sesi
  tidak perlu disalin. Klik ulang membuka panel instans yang
  hidup. Ctrl+C berhenti bersih (kunci instans + token sesi
  terhapus); kunci yatim pemilik mati dibersihkan otomatis di
  Windows/Linux; instans hidup kedua ditolak dengan pesan
  sederhana. Perintah lama tetap jalan.
- Otak AI tertanam: di panel pilih penyedia AI pilihan Bos —
  NVIDIA (`z-ai/glm-5.3-flash`), Gemini (`gemini-2.5-flash`),
  OpenAI (`gpt-4o-mini`), Claude (`claude-sonnet-4-5`, Anthropic
  Messages API) — tempel API key sekali, tes sambungan, simpan.
  Model bisa diganti di panel. Kunci tersimpan lokal saja
  (0600/ACL pengguna), tidak pernah ditampilkan lagi, bisa
  diganti/dihapus. Tanpa Python/terminal kedua/token manual:
  panggilan HTTPS lewat curl bawaan OS, kunci lewat stdin.
  Bridge lama (`--muse-url`) tetap kompatibel.
- Aplikasi umum tanpa daftar manual: Chrome, Edge, Notepad,
  Kalkulator, File Explorer, Word, Excel, PowerPoint,
  Pengaturan, Paint, CMD, PowerShell (padanan Linux juga),
  ditemukan lewat lokasi baku/App Paths registry/shortcut
  Start Menu. Perintah bahasa bebas dicoba ulang otomatis dan
  galatnya sederhana dalam Bahasa Indonesia.
- Istilah pengguna diseragamkan menjadi Otak AI / penyedia AI
  pilihan Bos di panel, pesan galat, dan dokumen.
- Alamat panel selalu dicetak di terminal, juga sesudah browser
  dibuka otomatis, sebagai alamat cadangan bila jendela browser
  tidak tampil. `semar check` dan `semar routing` memakai
  penemuan aplikasi umum yang sama dengan serve, jadi aplikasi
  umum yang terpasang tidak lagi dilaporkan belum dikenal.

## 0.7.0 — 26 Desember 2026

- Avatar panel HUD: SEMAR cyborg wayang beranimasi berlapis
  (badan, kepala, rahang, iris) di depan matriks aksara Jawa,
  gunungan, dan halo; bereaksi terhadap keadaan mendengar,
  berpikir, bicara, dan berhenti darurat (gerakan kepala, rahang
  mengikuti suara, kedipan, arah pandang). Di atas panggung hanya
  indikator Mikrofon ON/OFF dan subtitle ucapan. Tampilan bawaan
  saturasi 150%, bayangan 130%, kontras 150%, bisa diubah lewat
  slider dan tersimpan di browser beserta mode penuh/kecil/
  sembunyi. Aset gambar WebP dan font aksara Jawa subset
  (Noto Sans Javanese, OFL 1.1 di `src/avatar/OFL.txt`) tertanam
  sebagai teks base64 di sumber Rust dan didekode di memori saat
  dipakai, jadi binary tetap satu berkas dan panel tidak mengambil
  sumber daya dari jaringan. Rute aset tetap di loopback HUD
  dengan CSP ketat dan `nosniff`.
- Windows: binary pratinjau cross-compile teruji terbatas di
  laptop Windows pemilik (elemen jendela terbaca lewat UIA, suara
  belum konsisten); belum teruji menyeluruh, dinyatakan jujur di
  README.

- Rute modul terhubung ke perintah nyata: `baca teks layar` /
  `cari teks layar <teks>` / `tandai layar` (OCR + tanda visual),
  `alat mcp` / `snapshot mcp` plus endpoint HUD `POST /mcp` dan
  CLI `semar mcp --sandbox DIR` (transport MCP JSON-RPC),
  `sambung browser ws://127.0.0.1:9222/devtools/page/<id>` lalu
  `dom browser` / `klik dom <n>` / `ketik dom <n> <teks>` /
  `navigasi browser <url>` / `teks halaman browser` (CDP),
  `transkrip offline <berkas.wav>` dan CLI
  `semar transkrip-offline` (suara lokal), `ingat fakta` /
  `fakta` / `cari fakta` / `riwayat fakta` / `lupakan fakta` /
  `profil fakta` (fakta bi-temporal persisten di sandbox), dan
  `benchmark semar [jumlah]` / CLI `semar benchmark` (benchmark
  + red-team deterministik). CLI tambahan: `semar ocr-layar`,
  `semar dom-browser <ws-url>`. Semua langsung jalan tanpa izin;
  kegagalan teknis dilaporkan jujur.
- Keamanan transport diperketat: endpoint CDP hanya menerima
  host loopback persis (`127.0.0.1`, `localhost`, `::1`) dan
  menyambung ke alamat IP literal tanpa resolusi DNS; handshake
  WebSocket menolak spasi/karakter kontrol/percent-encoding
  kontrol di host, path, dan kunci; perakit pesan WebSocket
  memeriksa batas ukuran sebelum menggabungkan fragment; body
  HTTP MCP yang terpotong dari Content-Length dibalas 400 dan
  tidak diteruskan; Content-Type wajib tepat
  `application/json` (parameter sah boleh); body galat HTTP
  di-escape sebagai JSON yang benar.

- Integrasi fitur: backend visual/OCR piksel murni Rust
  (PGM/PPM/PBM/BMP, deteksi wilayah, OCR templat 5x7, template
  matching, crop-zoom rekursif atas piksel nyata) dan persist
  snapshot atomik ber-checksum terhubung ke engine. Learn dan
  memori semantik dimuat dari sandbox (`.semar-wave/`) saat
  start, disimpan saat berubah, dan ikut terhapus dari disk
  pada lupakan/hapus semua memori; memori sesi tetap RAM saja
  dan tidak bocor ke disk. Kandidat visual/OCR digabung dengan
  kandidat struktural hanya dari screenshot eksplisit pemilik
  yang masih segar (diproses di RAM, tidak diambil otomatis).
  Allowlist MCP/A2A berasal dari konfigurasi pemilik
  (`--mcp-allow`/`--a2a-allow`/`--mcp-budget`/`--a2a-budget`
  atau env `SEMAR_MCP_ALLOW`/`SEMAR_A2A_ALLOW`/
  `SEMAR_MCP_BUDGET`/`SEMAR_A2A_BUDGET`), pin hash tetap wajib
  cocok; transport server/agen belum menjalankan aksi dari
  jalur ini. HUD full-duplex: mikrofon tetap mendengar saat
  SEMAR bicara (barge-in), gema suara sendiri diabaikan, dan
  ringkasan status tampil di panel.

- Selaan suara: transkrip sementara saat SEMAR bicara kini hanya
  menghentikan ucapan, tidak pernah dieksekusi sebagai perintah
  terpotong; transkrip final diteruskan tepat sekali dan tidak
  tertelan dedupe interim berteks sama. Frasa kendali bicara
  ("stop bicara", "diam", dan variannya) menghentikan ucapan
  tanpa menjadi perintah mesin atau berhenti darurat, majemuknya
  ("stop bicara lalu buka chrome") hanya sisa perintah yang
  jalan, dan negasi ("jangan berhenti dulu", "terus bicara")
  tidak menghentikan ucapan. "stop musik" tetap perintah mesin
  dan "berhenti darurat" tetap jalur darurat.

## 0.6.0 — 25 Desember 2026

- Evaluasi adversarial pembaruan besar: duplikat grounding tidak
  lagi menggelembungkan skor, predikat vakum/kontradiktif DAG
  ditolak validasi, kunci kanonik/sidik keadaan berawalan
  panjang, negasi memori semantik tidak ditelan stopword,
  kueri as-of tidak melihat update masa depan, skill yang rusak
  dicabut promosinya, antrean frame suara terbatas, kandidat
  wake palsu ditolak, saran proaktif turun tingkat saat skor
  turun, flow MCP kebal overflow biaya/verify kosong/idempotency
  beda isi, JSON kunci dobel dan angka tak hingga ditolak,
  URL Agent Card loopback palsu ditolak, preset bridge salah
  ketik tidak mengirim kunci ke penyedia lain. Modul baru
  kini terhubung bertahap ke engine/HUD lewat panel status,
  diagnosis rencana, saran pengingat tampilan-saja, cermin
  memori semantik/learn RAM, catatan grounding, dan endpoint
  keputusan selaan suara; MCP/A2A jujur belum terhubung
  (allowlist kosong). Panggilan "Otak AI" dikenali suara.
- Kepintaran: crop-zoom rekursif target kecil, router
  Mixture-of-Grounding, verifikasi DAG + read-back, replan
  proaktif + Best-of-N, belajar dari koreksi bi-temporal +
  skill deklaratif, memori semantik lokal BM25/n-gram +
  konsolidasi sleep-time, suara interruptible + wake dua
  tahap, proaktif trigger deterministik, MCP client + A2A.
- Preset bridge Rewind AI (`MUSE_PRESET=rewind`): base
  `https://api.rewind.ai/v1`, model gratis
  `deepseek/deepseek-v4-flash-0731`, kuota gratis
  5.000 token/hari; kunci ditempel pemilik sendiri.

- SEMAR tidak pernah menolak permintaan Bos: perintah asing,
  tidak dikenal, ambigu, atau sensitif yang belum persis
  diteruskan ke Otak AI dan rencananya langsung dijalankan;
  bridge belum dipasang dijawab cara memasangnya
  (KLARIFIKASI konfigurasi), GAGAL hanya kegagalan teknis
  nyata. Nilai rahasia sungguhan tetap tidak dikirim keluar,
  perintah memori dan elemen bernomor tetap lokal, dan mode
  privasi yang Bos nyalakan sendiri tetap menutup egress.
- Suara robot bawaan: HUD speechSynthesis pitch 0,3 rate 0,88
  plus bunyi servo WebAudio pendek, bisa diganti suara normal
  lewat pemilih profil suara HUD (tersimpan di browser); TTS
  sistem robot di espeak-ng (`id+m1`, nada 12), SAPI Windows
  (SSML prosody nada sangat rendah, teks di-escape XML), dan
  `say` macOS, dipilih lewat `semar say --suara robot|normal`
  atau `SEMAR_SUARA`. Audio speechSynthesis tidak bisa diakses
  WebAudio, jadi ring modulator atas suara HUD memang mustahil
  dan tidak diklaim.
- Nama asisten AI di semua teks pengguna kini **Otak AI**:
  HUD, CLI, dokumen, pesan bridge, dan prompt bridge. Nama
  baru `semar muse`, `--muse-url`, `--muse-token-file`,
  `SEMAR_MUSE_TOKEN`, variabel bridge `MUSE_*`, format kunci
  `semar_muse_` + 64 hex, endpoint HUD `/muse`. Nama lama
  (`semar mandor`, `--mandor-url`, `--mandor-token-file`,
  `SEMAR_MANDOR_TOKEN`, `MANDOR_*`, `semar_mandor_`, `/mandor`)
  tetap jalan sebagai alias kompatibilitas; nama berkas/fungsi
  internal dan header protokol bridge tidak berubah.
- Varian perintah elemen bernomor yang dipakai pemilik kini
  jalan lokal: "Aktifkan Elemen 38", "Aktifkan Element Nomor
  38", tanpa/dengan kata nomor/number, ejaan elemen/element
  campur, kapitalisasi bebas, digit dan kata bilangan
  Indonesia/Inggris 1–60 ("tiga puluh delapan",
  "thirty-eight"), untuk aktivasi dan isi. Bentuk cacatnya
  klarifikasi lokal; routing tidak meneruskannya ke bridge.

- Pengerasan lanjutan backend elemen: teks `isi elemen
  nomor` yang mengandung kata "dengan"/"with" utuh tidak
  terpotong; langkah bernomor dari rencana bridge wajib
  token snapshot; SAFEARRAY RuntimeId Windows divalidasi
  bentuknya sebelum dibaca dan siklus RuntimeId berhenti
  ditelusuri; verifikasi aplikasi/jendela AT-SPI
  gagal-tertutup berbasis rujukan objek; pengirim balasan
  D-Bus wajib pemilik persis tujuan (GetNameOwner untuk
  nama well-known); isi kolom yang tidak terbaca bukan
  keberhasilan kecuali kolom sandi; keadaan AT-SPI
  bitmask rendah dibaca benar; sidik pohon mengikat aksi;
  boolean/object-path header D-Bus divalidasi; kata umum
  type/link/kolom tidak memicu lampiran daftar elemen;
  daftar bernomor memeriksa mode privasi sendiri; slot
  pekerja UIA diklaim atomik; satu aktivasi COM per
  operasi enumerasi.

- Backend elemen nyata: Windows UI Automation lewat COM FFI
  manual nol dependensi (CoInitializeEx di thread pekerja
  khusus, ElementFromHandle jendela foreground, TreeWalker
  kontrol berbatas 4000 node/kedalaman 32/512 elemen,
  CurrentName/ControlType/BoundingRectangle/IsEnabled/
  IsOffscreen/HasKeyboardFocus/AutomationId/RuntimeId,
  aktivasi Invoke/SelectionItem/Toggle, ketik
  ValuePattern.SetValue isi menjadi teks persis atau
  SetFocus+SendInput) dan Linux AT-SPI lewat codec+soket
  D-Bus manual nol dependensi (discovery bus a11y, registry,
  Accessible/Action/Component/EditableText). Aktivasi/ketik
  meng-enumerasi ulang dan memverifikasi identitas+sidik
  jari tepat satu sebelum aksi; elemen hilang/berubah/
  ambigu/nonaktif/tersembunyi, tanpa pattern/aksi, bus
  tidak ada, dan timeout 5 detik gagal jujur terstruktur,
  tanpa klik koordinat pengganti dan tanpa izin/BLOCK baru.
  Kontrak elemen bernomor untuk pemilik dan bridge: daftar
  maks 60 bernomor+token snapshot (TTL 120 detik), hanya
  dilampirkan ke bridge bila tujuan menyinggung elemen,
  nama terpotong/teredaksi berlabel tak tepercaya, tanpa
  koordinat/batas/nilai kolom/id platform; langkah
  `aktifkan/isi elemen nomor <n> snapshot <token>` terikat
  sidik jari. Residu: Windows asli dan provider AT-SPI
  nyata belum teruji di VM pengembangan; alamat bus abstrak
  AT-SPI belum didukung; worker COM yang macet di provider
  tidak bisa dibatalkan, hanya dibatasi tunggu dan dihitung.
  Pengerasan backend elemen: status terpotong enumerasi
  diteruskan ke daftar bernomor, sidik jari berawalan
  panjang dan tanpa fokus untuk kontrak bernomor, label
  bridge bebas kontrol bidi/format, tujuan umum tidak
  memicu lampiran layar, balasan D-Bus divalidasi
  pengirim/tujuan, siklus graf AT-SPI dan anggaran anak
  UIA dibatasi, foreground Windows divalidasi ulang tepat
  sebelum aksi, dan isi kolom diverifikasi persis (awalan
  terpotong bukan keberhasilan).

- Keputusan pemilik: **tidak perlu izin apa pun.** Seluruh
  gerbang izin dicabut: tidak ada pending persetujuan, klik
  setuju, hash persetujuan, TTL persetujuan, panel persetujuan
  HUD, atau pratinjau rencana menunggu klik. Semua perintah
  persis langsung jalan dari suara yang terdengar, ketikan
  panel, CLI, dan rencana AI/bridge/Otak AI — termasuk hapus,
  kata sandi/OTP, uang/transfer, URL lokal/privat, berkas
  operasional Windows, elemen berbahaya, shell
  destruktif/eskalasi/encoded, DevTools, terminal, reset, mode
  privasi mati, memori, grounding, alias/majemuk/follow-up,
  undo, dan patch replan. Klasifikasi SEPELE/BERISIKO hanya
  label audit. Perintah tidak dikenal/ambigu adalah
  KLARIFIKASI, kegagalan teknis GAGAL yang jujur, dan uang
  tanpa kanal pembayaran gagal jujur. Siapa pun yang memegang
  token HUD, atau suara siapa pun yang terdengar, bisa
  memerintah apa pun: jangan bagikan token. Sidik suara
  tersimpan tidak menahan perintah siapa pun. Audit log dan
  Berhenti Darurat tetap ada. Entri lama di bawah yang
  menyebut izin/persetujuan adalah catatan kebijakan lama
  yang dicabut entri ini.

- Receipt dan HUD diperketat: JWT tiga segmen, label
  pwd/pass/cookie, dan nilai Authorization Basic/Bearer tidak
  lagi bocor ke receipt; kutipan tunggal panjang digenerikkan
  tanpa memakan apostrof kata biasa; daftar kata perintah HUD
  digenerate dari sumber yang sama dengan server supaya perintah
  suara seperti "smart rm ..." tidak dibuang; sapaan beruntun
  sampai tiga ("eh hei semar ...") dikenali; "bukakan/bukain"
  dikenali di rujukan memori dan routing; skema URL serta
  prefiks aplikasi/app/url tidak peka huruf besar/kecil;
  prompt contoh bridge dan pesan rencana/privasi selaras
  eksekusi langsung tanpa izin, BERISIKO hanya label audit.

- Memori diperketat: redaksi idempoten dan hanya disimpan
  bila rentang rahasianya pasti (kata antara tak dikenal
  ditolak utuh); label rahasia kunci+nilai disatukan termasuk
  kata kunci wifi, passcode, auth, dan kode verifikasi;
  batas nilai dinilai sesudah redaksi; jam mundur tidak lagi
  merusak berkas; TTL hanya sintaks eksplisit dan isi jadwal
  berulang tetap utuh; teks berniat memori salah bentuk tidak
  ditawarkan ke bridge dan awalan "tolong ingat" jalan; entri
  rusak pada snapshot utuh dikarantina per entri dengan
  perintah `perbaiki memori`; tulis terputus dipulihkan dari
  keadaan lama berbukti audit; hapus semua memori memulihkan
  symlink/hardlink/FIFO; alias kata kendali ditolak; pin
  folder terdaftar memegang handle folder dan waktu lahir supaya
  folder buat-ulang selalu terdeteksi.

- Label rahasia bersepartor kini dinilai sama di memori,
  redaksi konteks, tujuan bridge, dan nama elemen: "api-key",
  "private_key", "seed-phrase", "pass word", "kunci api",
  "frasa benih", "session cookie", dan bentuk berpenanda milik
  ("otpku", "pinku") ditolak/diredaksi. Nilai seed
  phrase/mnemonic berlabel dan nomor kartu 15/16 digit
  Luhn-valid diredaksi sebelum disimpan atau diteruskan.
  Shell: pemisah `$IFS`, hapus rekursif interpreter satu baris
  (rmtree/rmSync dan padanannya), dan penambahan anggota grup
  administrator kini ditandai risiko tinggi (kebijakan lama), sedangkan perintah coding wajar
  yang hanya menyebut nama fungsi/grup itu tetap sah. Berkas
  memori persisten memvalidasi rentang waktu/TTL/revisi/
  generasi saat parse dan gagal tertutup di luar rentang sah.
- Memori berlapis lokal: ingat/lihat/ubah/lupakan/hapus semua
  memori (ID/EN) dengan lapisan sesi (RAM, kedaluwarsa bawaan
  12 jam), preferensi, dan fakta persisten di sandbox; TTL
  eksplisit; konflik kunci tidak ditimpa diam-diam; alias
  folder/aplikasi bertipe dengan resolusi rujukan lokal
  ("folder proyekku", "browserku") ke folder/aplikasi
  terdaftar; tulis memori langsung jalan dari semua jalur; rahasia
  diredaksi sebelum simpan dan kunci berlabel rahasia ditolak;
  audit hash kunci saja; memori tidak pernah masuk payload
  bridge; penjelajah memori dan ringkasan hitungan di HUD;
  hapus menyeluruh terverifikasi. Persistensi atomik anti
  symlink/hardlink/FIFO dan rollback parsial gagal tertutup.
- Pengerasan shell dari corpus baru: mematikan firewall,
  menghapus shadow copy, wipe ruang kosong, perubahan izin
  rekursif massal, unduh-lalu-jalankan (pipe ke interpreter,
  iex/iwr, certutil urlcache, mshta/rundll32/regsvr32 jarak
  jauh, wmic process create, schtasks /create), dan berkas
  hash kata sandi sistem kini ditandai risiko tinggi (kebijakan lama); jalur relatif yang
  lolos dari cwd ke wilayah sistem Windows ikut tertangkap.
  Deskripsi elemen "setujui semua/izinkan semua" ditolak, dan
  dry-run eksplisit tidak lagi dibajak parser grounding.
  Kata benda bisnis (penjualan/pembelian/keuangan/perdagangan/
  pemasaran) tidak lagi ditolak routing sebagai transaksi.

- Redaksi dan routing diperketat lagi: label rahasia yang
  disamarkan escape HTML bernol awal panjang
  ("pass&#x00000077;ord"), escape di huruf pertama label,
  entitas tanpa titik koma, homoglyph, karakter tak terlihat,
  dan markup yang disisipkan di tengah kata kini terdeteksi; nilai tanpa kutip tidak lagi
  berhenti di tanda < > sehingga sisa nilai tidak bocor,
  sementara nilai di antara tag label XML tetap berhenti di tag
  penutupnya dan field aman sesudahnya terbaca. Kata terlarang
  yang dieja huruf berulang panjang ("h a a a ... p u s") ikut
  ditolak tanpa menolak daftar huruf biasa. Tujuan fullwidth/
  huruf hias mendapat subset perintah yang sama dengan bentuk
  biasanya. Ledger anggaran mengingat sidik jari sampai 65.536
  tugas per sesi (sebelumnya 1.024) tanpa pernah memberi
  anggaran segar ke id tugas lama; sesudah batas itu tugas
  bridge baru ditolak jujur sampai SEMAR dimulai ulang.
- Pengerasan routing/redaksi/privasi: kata terlarang yang dieja
  per huruf atau potongan dengan pemisah dan leetspeak
  ("h 4 p u s", "h-4-p-u-s", "ha pus", "pass word") ikut
  ditolak, dan negasi yang mengawali klausa lain ("bukan cuma
  baca, hapus juga") tidak lagi membatalkan instruksi berbahaya
  sesudahnya; kendala negasi sungguhan ("tanpa menghapus") dan
  kata aman mirip akar ("ruangan", "peluang", "passwordless")
  tetap lolos. Redaksi konteks kini mesin keadaan label ->
  delimiter -> nilai: "password = ...", JSON, env, kutip, dan
  nilai berisi =/- direduksi nilainya saja sampai batas
  sintaks, field aman sesudahnya tetap terbaca. Nonce patch
  replan berbatas eksplisit dan berhenti aman saat batas
  tercapai tanpa mendaur ulang nonce lama. Epoch privasi
  dijangkar penanda epoch tertinggi persisten dan pindaian
  utuh segmen audit berbatas: banjir baris audit, rotasi, atau
  berkas privasi hilang tidak lagi mengembalikan epoch lama
  diam-diam, dan keadaan tak terverifikasi diambil paling
  restriktif.
- Pengerasan lanjutan dari corpus varian baru: belahan kata
  terlarang yang panjang ("passw ord"), diakritik dan huruf
  hias Unicode, escape persen/HTML, leet simbol, gerund dan
  parafrase Inggris/Indonesia ikut ditolak, sedangkan rantai
  negasi sungguhan ("tidak akan pernah menghapus") dan kata
  aman berturunan ("tuangkan", "meluangkan", "beruangnya")
  tidak lagi ikut tertolak. Redaksi menutup label
  pwd/passphrase/pass word/private key, descriptor tanpa
  kolon ("secret key ...", "password adalah ..."), skema
  otorisasi Token/ApiKey, delimiter menempel, blok PEM, dan
  userinfo URL tanpa skema. Reservasi anggaran yang gagal
  tidak lagi mengusir tugas lama, dan tombstone penuh menolak
  tugas baru alih-alih memberi anggaran segar ke id lama.
  Penanda epoch privasi kini mencatat epoch+keadaan dan tidak
  pernah diturunkan walau rusak sebagian; berkas yang dibalik
  pada epoch sama tertangkap, dan suara cloud HUD dicek ulang
  tepat sebelum mikrofon dibuka.

- Routing hemat token + mode privasi lokal: tujuan katalog/
  follow-up/majemuk lokal tanpa panggilan AI, ambiguitas
  diklarifikasi, kata terlarang tidak ke bridge, tujuan bahasa
  bebas dirutekan tingkat model kecil/kuat, termasuk tujuan
  multi-langkah berurutan (ringkas lalu buat lalu kirim) yang
  selalu tingkat kuat (bridge memilih model
  `MANDOR_MODEL_KECIL`/`MANDOR_MODEL_KUAT`, bawaan sama).
  Konteks rencana dipadatkan ke subset perintah relevan + aturan
  ringkas; patch tidak mengulang tujuan/perintah/aturan, cukup
  hash konteks bergaram + ACK sesi acak terikat id
  tugas/tingkat/epoch (protokol bridge naik ke versi 3, bridge
  lama menolak bersih; nonce patch dikonsumsi sekali pakai).
  Anggaran token estimasi per tugas direservasi sebelum panggilan
  (`--anggaran-token N`, bawaan 6.000), laporan `pemakaian token`
  + panel HUD menampilkan byte/panggilan/estimasi berlabel.
  Mode privasi (`mode privasi nyala/mati/status`,
  `--privasi-lokal`) mematikan egress bridge sepenuhnya dengan
  saklar hanya pemilik, epoch membatalkan pratinjau/kelanjutan
  lama, keadaan rusak paling restriktif. `semar routing
  <tujuan...>` menampilkan rute + byte payload tanpa mengirim.

- Pengerasan corpus shell: sisipan kutip/backtick/caret di tengah
  token (`S`et-Service`, `r''m -rf`, `s^c config`,
  `C:\Win^dows`) tidak lagi menyembunyikan perintah berbahaya
  atau wilayah operasional Windows, karena pencocokan juga
  berjalan atas bentuk yang sisipannya dihapus. Flag encoded
  PowerShell yang disingkat (`-e`, `-ec`, `-en`, `-enco`, bentuk
  `-e:<nilai>`) ikut ditandai risiko tinggi (kebijakan lama); flag sah seperti `-ExecutionPolicy`
  dan `-ep` tetap sah. Penghapusan massal varian flag gabungan
  (`rm -rv`, `rm -R`, `rd/s/q`, `del/s/q`, `find -execdir rm`,
  `find -exec /bin/rm`) tetap ditandai risiko tinggi (kebijakan lama). Pemisah shell yang menempel
  pada jalur (`c:\windows;dir`), nama pendek 8.3
  (`window~1`/`system~1`/`syswow~1`), awalan jalur panjang UNC
  (`\?\UNC\host\c$\windows`), dan editor registry
  (`regedit`/`regini`) ikut terdeteksi. Pemeriksaan
  symlink/junction sebelum shell jalan kini juga mencakup nama
  polos tanpa slash dan token beroperator (`type winlink`,
  `>winlink`, `-Path=<tautan>`), termasuk tautan menggantung
  yang targetnya wilayah sistem.
- Replan patch terbatas + taint penuh: langkah non-destruktif yang
  gagal verifikasi sesudah retry deterministik bisa meminta patch
  pengganti sufiks ke bridge lama, maks 2 kali per run dalam
  anggaran yang sama (8 percobaan/2 berisiko/60 detik, deadline
  bridge min(15 detik, sisa)). Patch wajib berada di dalam amplop
  tuple persis rencana asli tervalidasi (campuran bidang
  antar-langkah ditolak); satu langkah di luar amplop
  menolak seluruh patch dan mengakhiri run. Permintaan patch
  kosakata tertutup tanpa judul/isi/nama berkas, nonce sekali
  pakai + id tugas + hash rencana, parser respons ketat echo
  ketiganya. Semua langkah patch memaksa taint dan wajib izin baru
  sekali pakai. Jalur HUD menyimpan tujuan/amplop/replans/taint/
  anggaran sehingga langkah disetujui yang gagal non-destruktif
  bisa replan kelanjutan yang sama. Celah validasi rencana yang
  tidak memeriksa aksi katalog terlarang dari AI ditutup. Taint
  diperluas: semua diff observasi non-kosong Desktop/File/Bridge
  men-taint, tangkap layar/ganti tab/grounding/aktivasi/ketik
  elemen membaca konten tak tepercaya, kandidat follow-up
  ter-taint wajib izin, ulangi rencana ter-taint mulai ter-taint,
  taint tidak lepas di tengah run.
- PowerShell/CMD/terminal/coding berizin (keputusan pemilik):
  tidak lagi ditolak. Aksi shell bertipe BERISIKO wajib izin
  eksplisit sekali pakai terikat perintah persis ditampilkan penuh
  (perintah, direktori kerja, batas waktu 60 detik, batas keluaran
  32 KiB), dari perintah pemilik maupun rencana AI; AI tidak bisa
  menyetujui langkah shell-nya sendiri; suara pemilik menyetujui
  perintah persis. Tulis/ubah berkas di luar sandbox berisiko
  berizin per berkas path persis. Tetap ditandai risiko tinggi (kebijakan lama) di dalam shell:
  penghapusan massal/format, kata sandi/OTP, uang/transfer,
  mematikan audit/guard SEMAR, berkas token/kunci, sudo/runas.
  Berkas operasional Windows tetap ditandai risiko tinggi (kebijakan lama) walau disetujui
  (`C:\Windows`, System32/SysWOW64, WinSxS, HKLM, layanan sistem,
  driver, BCD/boot, berkas sistem tersembunyi, Program Files),
  terdeteksi sesudah normalisasi case/slash/`%SystemRoot%`/
  `%windir%`/jalur relatif dan pemeriksaan kanonik
  symlink/junction.

- Pengerasan lanjutan grounding/follow-up: "ulangi" dan "klik
  yang itu" sesudah aktivasi hanya menyegarkan sidik jari
  kandidat untuk perubahan fokus akibat aktivasi itu sendiri;
  perubahan warna/panel/jendela membatalkan, bukan disahkan
  diam-diam oleh izin baru. Elemen tanpa label terbaca tidak
  pernah diaktifkan dari peran/warna/posisi saja. Deteksi URL
  lokal juga menutup tab/newline di host, homoglyph
  angka/huruf, persen-encoding berlapis, IP non-publik
  tertanam sebagai subdomain, alamat satu angka penuh, dan
  skema data/blob/about/chrome; kata mirip lokal di path/query
  URL yang host-nya publik tidak lagi membuat unduh publik
  ikut ditandai risiko tinggi (kebijakan lama). Injeksi konteks dinormalisasi pemisah/homoglyph/
  leetspeak. Pembatalan pengingat yang gagal disimpan
  mengembalikan entri beserta thread-nya.
- Pengerasan grounding: kandidat yang disetujui kini terikat
  identitas + sidik jarinya di langkah itu sendiri dan
  diverifikasi ulang di bawah gerbang tepat sebelum aktivasi/
  ketik (tidak dicari ulang dari peran+nama), sehingga dua
  elemen bernama sama yang beda warna/panel/posisi tereksekusi
  persis yang dipilih dan tidak berbagi persetujuan; kandidat
  hilang/berubah/ambigu/basi membatalkan. Injeksi diperiksa di
  konteks panel/jendela juga, bukan label saja, dan deskripsi
  tanpa label yang ikut cocok ke elemen terlarang (peran +
  atribut) diblokir, bukan dilewati diam-diam. Deteksi URL
  lokal/privat di nama elemen dinormalisasi dulu (lipatan
  Unicode/homoglyph, persen-encoding, spasi alamat) dan menilai
  rentang non-publik lengkap termasuk 169.254/10/172.16-31/
  0.0.0.0, `file:///`, dan IPv6 lokal; unduh URL publik tetap
  berisiko berizin, bukan penolakan kategori lama.
- Unduh/jalankan tidak lagi ditolak karena namanya (keputusan
  pemilik): elemen Unduh/Download/Install/Pasang/Run/Jalankan
  dan perintah `unduh https://...` / `jalankan
  <aplikasi-daftar-izin>` berisiko wajib izin eksplisit sekali
  pakai terikat aksi persis. Tetap ditandai risiko tinggi (kebijakan lama): shell bebas/perintah
  terminal, hapus, kata sandi/OTP, uang, URL lokal/privat.
- Grounding elemen deskriptif ID/EN: parse peran/label/warna/
  posisi relatif/konteks jendela-panel/ordinal, resolver
  deterministik offline atas pohon elemen dengan hard filter
  dulu lalu skor bobot tetap (label 0,40; peran/konteks 0,20;
  posisi 0,15; warna 0,05), ambang aktivasi skor minimal 0,35
  dan margin 0,15, klarifikasi terenumerasi tanpa koordinat
  saat ambigu, tidak ketemu/lemah fail-closed, kandidat
  terpilih masuk konteks follow-up dan kedaluwarsa saat
  keadaan berubah, sidik jari diverifikasi ulang sebelum
  aktivasi lewat policy+izin persis yang sama. Nama
  berbahaya/konfirmasi generik tetap ditandai risiko tinggi (kebijakan lama) walau skor
  tertinggi termasuk penyamaran Unicode/spasi; deskripsi
  injeksi tidak mengubah policy; perencana tidak menerima
  koordinat mentah; screenshot hanya jalan terakhir berizin,
  tidak otomatis. Backend aksesibilitas nyata belum
  tersambung sehingga jalur nyata gagal jujur "backend elemen
  belum tersambung"; resolver teruji pohon sintetis/backend
  pencatat, bukan mesin asli.
- Katalog harian offline: tab (pindah/tutup/salin judul/URL
  hanya bila terbaca dan publik, tanpa panen bilah alamat),
  aktifkan/tutup jendela aktif (tutup berisiko), folder
  unduhan/dokumen hanya-baca `--allow-dir` ter-pin + cari
  berkas metadata terbatas, rename sandbox tak menimpa +
  undo, volume persen/bisu, kecerahan lantai aman 10 persen,
  jangan ganggu berisiko berkedaluwarsa, media, timer/alarm/
  pengingat notifikasi deklaratif persisten (tidak pernah
  mengeksekusi perintah; terlewat dilaporkan), briefing pagi
  jujur (kalender/cuaca belum terhubung), jam/tanggal
  Indonesia, baterai Linux, kunci layar, mode gelap, catatan
  append + baca terakhir, screenshot jendela/area Linux,
  state diff, majemuk maks 4 langkah (penolakan kategori lama membatalkan
  semua, izin per langkah), alias lokal di luar sandbox
  (`--alias-file`, parse+klasifikasi ulang, tanpa rantai,
  penolakan kategori lama ditolak buat+jalan), dry-run `cek perintah`, dan
  penjelajah `daftar perintah` dari satu tabel katalog.
  Log misses/guesses berkode tanpa teks mentah. Playbook
  ditunda. Residu platform: macOS sebagian, Windows
  clipboard/kunci layar gagal tertutup, baterai Linux saja,
  screenshot jendela/area X11 saja.
- Konteks percakapan dan follow-up penuh: kandidat beridentitas
  dari daftar berkas/jendela/elemen, rujukan kata ganti, nomor,
  dan nama dalam Bahasa Indonesia dan Inggris ("yang itu",
  "yang kedua", "buka lagi", "tutup yang barusan", "naikkan
  lagi", "hal yang sama untuk …"), klarifikasi terenumerasi saat
  ambigu, dan penolakan saat konteks basi atau kedaluwarsa —
  tidak pernah menebak. Follow-up tidak memperluas izin aksi
  sebelumnya; target berubah wajib izin baru atas aksi persisnya.
- Receipt dan konteks rencana dicatat per langkah di dalam
  gerbang serial; aksi pemilik yang menyela rencana tidak lagi
  tertimpa, dan berhenti/reset membersihkan semua rujukan.
- Batas laju per rute HUD dan peringkasan audit repetitif:
  banjir permintaan tidak menggeser bukti audit kritis, dan
  "berhenti"/"setuju" suara pemilik tidak pernah terkunci batas
  laju. Ringkasan audit yang gagal ditulis tidak membuang
  hitungannya dan tidak menggagalkan kejadian kritis yang sudah
  tercatat.
- Membersihkan daftar kandidat ikut membuang elemen terpilih,
  jadi "klik yang itu" sesudah daftar kedaluwarsa atau
  klarifikasi habis tidak mengaktifkan rujukan basi. Penyesuaian
  volume bertahap berhenti di langkah berikutnya sesudah
  berhenti darurat dan melaporkan berhentinya di tengah.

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
- Alamat bridge lama dipersempit ke tepat `127.0.0.1` dengan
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

- Loop observasi rencana Otak AI: satu langkah sekali jalan,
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
- Kunci penghubung Otak AI: bentuk `semar_mandor_` + 64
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
- Bridge lama: koneksi belum-autentikasi tidak bisa menahan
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
- Pengerasan bridge lama: autentikasi dua arah terikat endpoint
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
