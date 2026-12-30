//! SEMAR v0.9.8 — jembatan penyambung subsistem v0.9.8 ke HUD.
//!
//! Modul-modul v0.9.8 (`shadow_desktop`, `wayang_overlay`,
//! `workflow_compiler`, `proactive_autopilot`, `local_swarm`,
//! `termux_bridge`, `hw_autodetect`, `auto_updater`) sebelumnya
//! hanya perpustakaan: simbol Win32-nya (`CreateDesktopW`,
//! `SetThreadDesktop`, `SetLayeredWindowAttributes`,
//! `CreateEllipticRgn`) tidak tertaut ke biner karena tidak ada
//! jalur kode nyata yang memanggilnya. `JembatanV098` adalah
//! titik masuk tunggalnya dari `server.rs`: rute-rute di bawah
//! dipanggil sesudah verifikasi token sesi yang sama dengan rute
//! HUD lain (semua POST + JSON, pola server yang sudah ada).
//!
//! Keputusan pemilik tetap menang: tidak ada gerbang konfirmasi
//! baru di sini. Rute-rute ini langsung jalan untuk pemegang
//! token sesi; klasifikasi clipboard hanya menyensor rahasia
//! dari ringkasan yang dikembalikan, bukan menahan perintah.
//!
//! Rute (semua POST, token sesi wajib di server):
//! - `/v098/status` — profil hardware + status subsistem.
//! - `/workflow/cocok` — pencocokan intent lokal 0 token
//!   (pencocokan saja; eksekusi DAG belum lewat rute ini).
//! - `/autopilot/clipboard` — klasifikasi teks clipboard sadar
//!   privasi (rahasia disensor dari ringkasan).
//! - `/overlay/status` — baca status mesin overlay wayang
//!   (baca-saja; tidak mengubah status).
//! - `/overlay/aktifkan` — buat jendela overlay Win32 native
//!   (di luar Windows gagal jujur).
//! - `/shadow/status` — kesiapan desktop bayangan.
//! - `/shadow/buka` — buka sesi desktop bayangan terisolasi.
//! - `/swarm/status` — anggaran pekerja paralel adaptif.
//! - `/termux/status` — kesiapan modul jembatan Termux
//!   (belum terhubung ke HP mana pun sampai pairing dipasang).
//! - `/perbarui/lepas` — versi berjalan + saluran turunan versi
//!   saja. Rute ini tidak memeriksa jaringan, tidak memverifikasi
//!   SHA-256, dan tidak mengunduh/memasang apa pun sendiri;
//!   field-nya menyatakan itu apa adanya.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::hw_autodetect::{deteksi_otomatis, RekomendasiHardware};
use crate::local_swarm::{AnggaranSwarm, PengendaliSwarm};
use crate::proactive_autopilot::{klasifikasi_clipboard, KategoriClipboard, MesinAutopilot};
use crate::shadow_desktop::ShadowDesktop;
use crate::wayang_overlay::{
    FrameWayang, JendelaWayangWin32, KonfigurasiOverlay, MesinOverlayWayang, StatusWayang,
};
use crate::workflow_compiler::{kompilasi_dag, AksiWorkflow, KompilatorWorkflow, LangkahDag};

/// Daftar rute wiring yang aktif; dinyatakan di respons
/// `/v098/status` supaya HUD/audit bisa melihatnya apa adanya.
pub const DAFTAR_RUTE_V098: &[&str] = &[
    "/v098/status",
    "/workflow/cocok",
    "/autopilot/clipboard",
    "/overlay/status",
    "/overlay/aktifkan",
    "/shadow/status",
    "/shadow/buka",
    "/shadow/jendela",
    "/swarm/status",
    "/termux/status",
    "/perbarui/lepas",
];

/// Respons HTTP sederhana untuk disambungkan ke `server.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsHttpV098 {
    pub status_code: u16,
    pub body: String,
}

impl ResponsHttpV098 {
    fn ok_json(body: String) -> Self {
        Self {
            status_code: 200,
            body,
        }
    }

    fn galat(status_code: u16, pesan: &str) -> Self {
        Self {
            status_code,
            body: format!(r#"{{"ok":false,"error":"{}"}}"#, escape_json(pesan)),
        }
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Ambil nilai string satu field JSON datar (`"kunci":"nilai"`),
/// cukup untuk body rute wiring yang bentuknya kita tentukan
/// sendiri. Escape dasar `\"`, `\\`, `\n`, `\r`, `\t`, `\/`
/// dibuka; escape lain dibiarkan apa adanya sesudah backslash.
fn field_string_json(body: &str, kunci: &str) -> Option<String> {
    let pola = format!("\"{kunci}\"");
    let mulai = body.find(&pola)? + pola.len();
    let sisa = body[mulai..].trim_start();
    let sisa = sisa.strip_prefix(':')?.trim_start();
    let sisa = sisa.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = sisa.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                lain => out.push(lain),
            },
            c => out.push(c),
        }
    }
}

/// Teks masukan rute: field JSON pertama yang ada dari daftar
/// kunci, atau body mentah bila bukan objek JSON.
fn teks_masukan(body: &str, kunci: &[&str]) -> String {
    for k in kunci {
        if let Some(nilai) = field_string_json(body, k) {
            return nilai;
        }
    }
    let mentah = body.trim();
    if mentah.starts_with('{') {
        String::new()
    } else {
        mentah.to_string()
    }
}

/// State terpadu subsistem v0.9.8, ringan untuk laptop iGPU.
pub struct JembatanV098 {
    pub profil_hw: RekomendasiHardware,
    pub anggaran_swarm: AnggaranSwarm,
    pub pengendali_swarm: PengendaliSwarm,
    pub kompilator_wf: Mutex<KompilatorWorkflow>,
    pub mesin_autopilot: Mutex<MesinAutopilot>,
    pub mesin_overlay: Mutex<MesinOverlayWayang>,
    pub shadow_desktop: Mutex<Option<Arc<ShadowDesktop>>>,
    /// Saluran ke thread khusus pemilik jendela overlay.
    /// Jendela Win32 punya afinitas thread (dibuat, dipompa
    /// pesannya, dan dihancurkan di thread yang sama), jadi
    /// jendelanya tidak disimpan langsung di state bersama.
    pub jendela_overlay: Mutex<Option<Sender<FrameWayang>>>,
}

impl Default for JembatanV098 {
    fn default() -> Self {
        Self::baru()
    }
}

/// Workflow bawaan yang didaftarkan supaya pencocokan intent
/// lokal langsung bisa dicoba dari HUD. Langkahnya penanda
/// (`NoOp`): rute `/workflow/cocok` hanya mencocokkan, belum
/// mengeksekusi DAG, dan itu dinyatakan apa adanya di respons.
fn daftarkan_workflow_bawaan(komp: &mut KompilatorWorkflow) {
    let bawaan: [(&str, &str, &[&str]); 3] = [
        (
            "rapikan_downloads",
            "Rapikan Downloads",
            &[
                "rapikan folder downloads",
                "rapikan unduhan",
                "bereskan folder download",
            ],
        ),
        (
            "cadangan_dokumen",
            "Cadangan Dokumen",
            &[
                "cadangkan dokumen saya",
                "backup folder dokumen",
                "buat cadangan dokumen",
            ],
        ),
        (
            "ringkas_layar",
            "Ringkas Layar",
            &[
                "ringkas isi layar ini",
                "jelaskan yang ada di layar",
                "baca layar sekarang",
            ],
        ),
    ];
    for (id, nama, frasa) in bawaan {
        if let Ok(wf) = kompilasi_dag(
            id,
            nama,
            frasa.iter().map(|f| f.to_string()).collect(),
            vec![LangkahDag {
                id: "penanda".to_string(),
                deskripsi: "Penanda pencocokan; eksekusi DAG belum lewat rute ini".to_string(),
                aksi: AksiWorkflow::NoOp {
                    catatan: "pencocokan saja".to_string(),
                },
                tergantung_pada: vec![],
                butuh_konfirmasi: false,
                timeout_detik: 5,
            }],
        ) {
            komp.daftarkan(wf);
        }
    }
}

impl JembatanV098 {
    /// Inisialisasi subsistem v0.9.8 dari hardware lokal.
    /// Tanpa mode konfirmasi: pemegang token sesi langsung jalan,
    /// sama seperti seluruh HUD.
    pub fn baru() -> Self {
        let profil_hw = deteksi_otomatis();
        let ram_gb = (profil_hw.total_ram_mb / 1024).max(4);
        let anggaran_swarm = AnggaranSwarm::untuk_profil_igpu(ram_gb);
        let mut kompilator_wf = KompilatorWorkflow::default();
        daftarkan_workflow_bawaan(&mut kompilator_wf);
        Self {
            profil_hw,
            anggaran_swarm,
            pengendali_swarm: PengendaliSwarm::baru(),
            kompilator_wf: Mutex::new(kompilator_wf),
            mesin_autopilot: Mutex::new(MesinAutopilot::baru()),
            mesin_overlay: Mutex::new(MesinOverlayWayang::baru(KonfigurasiOverlay::default())),
            shadow_desktop: Mutex::new(None),
            jendela_overlay: Mutex::new(None),
        }
    }

    pub fn inisialisasi() -> Arc<Self> {
        Arc::new(Self::baru())
    }

    /// Nyalakan jendela overlay wayang native di thread khusus
    /// pemiliknya. Hanya Windows; platform lain gagal jujur
    /// dari modul overlay sendiri dan thread-nya langsung mati.
    pub fn aktifkan_wayang_overlay(&self) -> Result<(), String> {
        if self.overlay_aktif() {
            return Ok(());
        }
        let konfig = {
            let guard = self.mesin_overlay.lock().unwrap_or_else(|p| p.into_inner());
            guard.konfig()
        };
        let (tx_frame, rx_frame) = mpsc::channel::<FrameWayang>();
        let (tx_hasil, rx_hasil) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("semar-overlay-wayang".to_string())
            .spawn(move || {
                let jendela = match JendelaWayangWin32::buat(konfig) {
                    Ok(jendela) => {
                        let _ = tx_hasil.send(Ok(()));
                        jendela
                    }
                    Err(e) => {
                        let _ = tx_hasil.send(Err(e.to_string()));
                        return;
                    }
                };
                // Pompa pesan + terapkan frame terbaru di thread
                // pemilik jendela sampai saluran ditutup.
                loop {
                    match rx_frame.recv_timeout(Duration::from_millis(66)) {
                        Ok(frame) => {
                            let _ = jendela.terapkan_frame(&frame);
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    let _ = jendela.pompa_pesan_nonblocking();
                }
            })
            .map_err(|e| format!("thread overlay gagal dimulai: {e}"))?;
        match rx_hasil.recv() {
            Ok(Ok(())) => {
                let mut slot = self
                    .jendela_overlay
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                *slot = Some(tx_frame);
                Ok(())
            }
            Ok(Err(alasan)) => Err(alasan),
            Err(_) => Err("thread overlay berhenti sebelum jendela dibuat".to_string()),
        }
    }

    /// Buka sesi desktop bayangan terisolasi supaya pekerjaan
    /// latar tidak membajak mouse/jendela utama pemilik.
    pub fn buka_shadow_desktop(&self, nama_sesi: &str) -> Result<String, String> {
        let sesi = Arc::new(ShadowDesktop::buat(nama_sesi)?);
        let nama = sesi.nama().to_string();
        let mut slot = self
            .shadow_desktop
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *slot = Some(sesi);
        Ok(nama)
    }

    /// Ubah status overlay, terapkan ke jendela Win32 bila aktif,
    /// kembalikan frame-nya.
    pub fn perbarui_status_wayang(&self, status: StatusWayang, label: &str) -> FrameWayang {
        let frame = {
            let mut mesin = self.mesin_overlay.lock().unwrap_or_else(|p| p.into_inner());
            mesin.set_status(status, label);
            mesin.langkah_frame(0.066)
        };
        let mut slot = self
            .jendela_overlay
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(ref tx) = *slot {
            if tx.send(frame.clone()).is_err() {
                // Thread overlay mati: slot dibersihkan supaya
                // status berikutnya jujur tidak aktif.
                *slot = None;
            }
        }
        frame
    }

    fn shadow_aktif(&self) -> bool {
        self.shadow_desktop
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
    }

    fn overlay_aktif(&self) -> bool {
        self.jendela_overlay
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
    }

    /// Dispatcher rute wiring. `None` bila path bukan rute
    /// v0.9.8 (server lanjut ke handler lama). Token sesi sudah
    /// diverifikasi server sebelum fungsi ini dipanggil.
    pub fn tangani_rute_http(&self, path: &str, body: &str) -> Option<ResponsHttpV098> {
        match path {
            "/v098/status" => {
                let token_dihemat = self
                    .kompilator_wf
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .total_token_dihemat();
                let rute = DAFTAR_RUTE_V098
                    .iter()
                    .map(|r| format!(r#""{}""#, escape_json(r)))
                    .collect::<Vec<_>>()
                    .join(",");
                let json = format!(
                    r#"{{"ok":true,"versi":"{}","ram_mb":{},"igpu":{},"model_llm_disarankan":"{}","pekerja_swarm":{},"shadow_aktif":{},"overlay_aktif":{},"token_dihemat":{},"mode":"langsung_jalan_pemilik","konfirmasi":false,"rute":[{}]}}"#,
                    env!("CARGO_PKG_VERSION"),
                    self.profil_hw.total_ram_mb,
                    self.profil_hw.vram_diskrit_mb.is_none(),
                    escape_json(self.profil_hw.model_llm_disarankan),
                    self.anggaran_swarm.maks_pekerja_paralel,
                    self.shadow_aktif(),
                    self.overlay_aktif(),
                    token_dihemat,
                    rute,
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            "/workflow/cocok" => {
                let kueri = teks_masukan(body, &["perintah", "kueri", "command", "teks"]);
                if kueri.trim().is_empty() {
                    return Some(ResponsHttpV098::galat(
                        400,
                        "field perintah wajib ada untuk pencocokan workflow",
                    ));
                }
                let mut komp = self.kompilator_wf.lock().unwrap_or_else(|p| p.into_inner());
                let json = match komp.cari_intent_lokal(kueri.trim()) {
                    Some(cocok) => format!(
                        r#"{{"ok":true,"cocok":true,"workflow_id":"{}","skor":{:.3},"frasa_terdekat":"{}","token_terpakai":0,"catatan":"pencocokan lokal saja; eksekusi DAG belum lewat rute ini"}}"#,
                        escape_json(&cocok.workflow_id),
                        cocok.skor_kemiripan,
                        escape_json(&cocok.frasa_terdekat),
                    ),
                    None => r#"{"ok":true,"cocok":false,"token_terpakai":0}"#.to_string(),
                };
                Some(ResponsHttpV098::ok_json(json))
            }
            "/autopilot/clipboard" => {
                let teks = teks_masukan(body, &["teks", "clipboard", "isi"]);
                let (kat, cuplikan) = klasifikasi_clipboard(&teks);
                let disensor = kat == KategoriClipboard::SensitifDiabaikan;
                // Cuplikan aman hanya untuk kategori non-sensitif;
                // rahasia tidak pernah dikembalikan ke HUD.
                let json = format!(
                    r#"{{"ok":true,"kategori":"{:?}","disensor":{},"panjang_aman":{},"cuplikan":"{}"}}"#,
                    kat,
                    disensor,
                    cuplikan.len(),
                    escape_json(&cuplikan),
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            "/overlay/status" => {
                // Baca-saja: body apa pun tidak mengubah status
                // mesin overlay maupun jendelanya.
                let _ = body;
                let status = self
                    .mesin_overlay
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .status_saat_ini();
                let json = format!(
                    r#"{{"ok":true,"jendela_aktif":{},"status":"{}","baca_saja":true}}"#,
                    self.overlay_aktif(),
                    status.nama_status()
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            "/overlay/aktifkan" => match self.aktifkan_wayang_overlay() {
                Ok(()) => Some(ResponsHttpV098::ok_json(
                    r#"{"ok":true,"jendela_aktif":true}"#.to_string(),
                )),
                Err(alasan) => Some(ResponsHttpV098::galat(400, &alasan)),
            },
            "/shadow/status" => {
                let nama = self
                    .shadow_desktop
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .as_ref()
                    .map(|s| s.nama().to_string());
                let json = format!(
                    r#"{{"ok":true,"shadow_aktif":{},"nama":"{}","platform_windows":{}}}"#,
                    nama.is_some(),
                    escape_json(nama.as_deref().unwrap_or("")),
                    cfg!(windows),
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            "/shadow/buka" => {
                let nama = teks_masukan(body, &["nama", "sesi"]);
                let nama = if nama.trim().is_empty() {
                    "semar-shadow".to_string()
                } else {
                    nama.trim().to_string()
                };
                match self.buka_shadow_desktop(&nama) {
                    Ok(nama_penuh) => Some(ResponsHttpV098::ok_json(format!(
                        r#"{{"ok":true,"shadow_aktif":true,"nama":"{}"}}"#,
                        escape_json(&nama_penuh)
                    ))),
                    Err(alasan) => Some(ResponsHttpV098::galat(400, &alasan)),
                }
            }
            "/shadow/jendela" => {
                let sesi = {
                    let slot = self
                        .shadow_desktop
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    slot.as_ref().map(Arc::clone)
                };
                let Some(sesi) = sesi else {
                    return Some(ResponsHttpV098::galat(
                        400,
                        "desktop bayangan belum dibuka; panggil /shadow/buka dulu",
                    ));
                };
                // Thread segar tanpa jendela/hook dikaitkan
                // sementara ke desktop bayangan
                // (SetThreadDesktop), membaca daftar jendelanya,
                // lalu guard memulihkan desktop asal thread itu.
                let hasil = std::thread::Builder::new()
                    .name("semar-shadow-jendela".to_string())
                    .spawn(move || {
                        let _guard = sesi.kaitkan_thread_sementara()?;
                        sesi.daftar_jendela()
                    })
                    .map_err(|e| format!("thread shadow gagal dimulai: {e}"))
                    .and_then(|handle| {
                        handle
                            .join()
                            .map_err(|_| "thread shadow panik".to_string())?
                    });
                match hasil {
                    Ok(jendela) => {
                        let daftar = jendela
                            .iter()
                            .take(64)
                            .map(|j| format!(r#"{{"hwnd":{},"pid":{}}}"#, j.hwnd, j.pid))
                            .collect::<Vec<_>>()
                            .join(",");
                        Some(ResponsHttpV098::ok_json(format!(
                            r#"{{"ok":true,"jumlah_jendela":{},"jendela":[{}]}}"#,
                            jendela.len(),
                            daftar
                        )))
                    }
                    Err(alasan) => Some(ResponsHttpV098::galat(400, &alasan)),
                }
            }
            "/swarm/status" => {
                let json = format!(
                    r#"{{"ok":true,"maks_pekerja_paralel":{},"maks_total_tugas":{},"dibatalkan":{},"catatan":"anggaran adaptif dari RAM terdeteksi; swarm belum menjalankan tugas dari rute ini"}}"#,
                    self.anggaran_swarm.maks_pekerja_paralel,
                    self.anggaran_swarm.maks_total_tugas,
                    self.pengendali_swarm.apakah_dibatalkan(),
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            "/termux/status" => {
                // Modul jembatan siap (HMAC + anti-replay +
                // allowlist LAN/Tailscale), tetapi belum ada
                // pairing HP yang dipasang lewat jalur ini;
                // jangan mengklaim terhubung.
                let json = r#"{"ok":true,"modul":"termux_bridge","siap":false,"terhubung":false,"catatan":"jembatan Termux belum dipasangkan ke HP mana pun; pairing token belum dipasang"}"#
                    .to_string();
                Some(ResponsHttpV098::ok_json(json))
            }
            "/perbarui/lepas" => {
                // Jujur: rute ini hanya melaporkan versi berjalan
                // dan saluran turunannya. Ia tidak memeriksa
                // jaringan, tidak memverifikasi SHA-256 berkas
                // apa pun, dan tidak mengunduh/memasang sendiri;
                // verifikasi hash rilis tetap langkah manual
                // pemilik terhadap SHA256SUMS.
                let versi = env!("CARGO_PKG_VERSION");
                let saluran = if versi.contains('-') {
                    "pengembangan"
                } else {
                    "stabil"
                };
                let json = format!(
                    r#"{{"ok":true,"versi_saat_ini":"{}","saluran":"{}","verifikasi_sha256":false,"siap_cek":false,"catatan":"hanya versi berjalan; rute ini tidak memeriksa jaringan, tidak memverifikasi SHA-256, dan tidak mengunduh atau memasang pembaruan sendiri"}}"#,
                    versi, saluran
                );
                Some(ResponsHttpV098::ok_json(json))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rute_status_tanpa_gerbang_konfirmasi() {
        let j = JembatanV098::baru();
        let st = j
            .tangani_rute_http("/v098/status", "{}")
            .expect("rute /v098/status wajib ditangani");
        assert_eq!(st.status_code, 200);
        assert!(
            st.body
                .contains(&format!(r#""versi":"{}""#, env!("CARGO_PKG_VERSION"))),
            "{}",
            st.body
        );
        assert!(
            st.body.contains(r#""konfirmasi":false"#),
            "tidak boleh ada gerbang konfirmasi baru: {}",
            st.body
        );
    }

    #[test]
    fn workflow_cocok_bawaan_dan_kosong_ditolak() {
        let j = JembatanV098::baru();
        let cocok = j
            .tangani_rute_http(
                "/workflow/cocok",
                r#"{"perintah":"tolong rapikan folder downloads"}"#,
            )
            .expect("rute /workflow/cocok wajib ditangani");
        assert_eq!(cocok.status_code, 200);
        assert!(cocok.body.contains(r#""cocok":true"#), "{}", cocok.body);
        assert!(cocok.body.contains("rapikan_downloads"), "{}", cocok.body);
        let kosong = j
            .tangani_rute_http("/workflow/cocok", "{}")
            .expect("rute tetap ditangani");
        assert_eq!(kosong.status_code, 400);
    }

    #[test]
    fn clipboard_rahasia_disensor_dari_ringkasan() {
        let j = JembatanV098::baru();
        let rahasia = j
            .tangani_rute_http(
                "/autopilot/clipboard",
                r#"{"teks":"sk-secret-key-1234567890"}"#,
            )
            .expect("rute /autopilot/clipboard wajib ditangani");
        assert!(
            rahasia.body.contains(r#""disensor":true"#),
            "{}",
            rahasia.body
        );
        assert!(!rahasia.body.contains("sk-secret"), "{}", rahasia.body);
    }

    #[test]
    fn overlay_shadow_swarm_termux_perbarui_jujur() {
        let j = JembatanV098::baru();
        // overlay/status baca-saja: meminta "shadow" tidak
        // mengubah status mesin (tetap siaga bawaan).
        let ov = j
            .tangani_rute_http("/overlay/status", r#"{"status":"shadow"}"#)
            .expect("rute /overlay/status wajib ditangani");
        assert_eq!(ov.status_code, 200);
        assert!(ov.body.contains(r#""status":"siaga""#), "{}", ov.body);
        assert!(ov.body.contains(r#""baca_saja":true"#), "{}", ov.body);
        assert!(!ov.body.contains("bekerja_di_shadow"), "{}", ov.body);

        let sh = j
            .tangani_rute_http("/shadow/status", "{}")
            .expect("rute /shadow/status wajib ditangani");
        assert!(sh.body.contains(r#""shadow_aktif":false"#), "{}", sh.body);

        let sj = j
            .tangani_rute_http("/shadow/jendela", "{}")
            .expect("rute /shadow/jendela wajib ditangani");
        assert_eq!(sj.status_code, 400, "{}", sj.body);

        let sw = j
            .tangani_rute_http("/swarm/status", "{}")
            .expect("rute /swarm/status wajib ditangani");
        assert!(sw.body.contains("maks_pekerja_paralel"), "{}", sw.body);

        let tx = j
            .tangani_rute_http("/termux/status", "{}")
            .expect("rute /termux/status wajib ditangani");
        assert!(tx.body.contains(r#""terhubung":false"#), "{}", tx.body);
        assert!(tx.body.contains(r#""siap":false"#), "{}", tx.body);

        let up = j
            .tangani_rute_http("/perbarui/lepas", "{}")
            .expect("rute /perbarui/lepas wajib ditangani");
        assert_eq!(up.status_code, 200);
        assert!(up.body.contains("versi_saat_ini"), "{}", up.body);
        assert!(up.body.contains("tidak mengunduh"), "{}", up.body);
        assert!(
            up.body.contains(r#""verifikasi_sha256":false"#),
            "{}",
            up.body
        );
        assert!(up.body.contains(r#""siap_cek":false"#), "{}", up.body);
        // Saluran diturunkan dari versi: -dev = pengembangan.
        let saluran_harap = if env!("CARGO_PKG_VERSION").contains('-') {
            r#""saluran":"pengembangan""#
        } else {
            r#""saluran":"stabil""#
        };
        assert!(up.body.contains(saluran_harap), "{}", up.body);

        assert!(j.tangani_rute_http("/bukan-rute", "{}").is_none());
    }
}
