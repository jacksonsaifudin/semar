//! SEMAR v0.9.9 — Facade Penyambung POST+JSON (`JembatanV099`) untuk `src/server.rs`.
//!
//! - Mengimplementasikan `Default` untuk masuk ke state server SEMAR secara bersih.
//! - Parser JSON RFC 8259 ketat (Pure Rust, tanpa dependensi eksternal): menolak body bukan JSON
//!   dengan HTTP `400`, mendukung notasi eksponen (`1e2`), escape `\uXXXX` (termasuk surrogate
//!   pair), dan batas kedalaman objek/array (maks 16).
//! - Seluruh rute adalah POST + JSON (batas 16 KiB) bertoken sesi
//!   pemilik: tanpa batas laju yang memblokir pemilik. Saat
//!   `darurat_aktif`, mutasi dibekukan `423`, tetapi rute baca
//!   (status, memori/skill cari, uia/suara ringkas, rutinitas
//!   cocok) dan berhenti (mic off, suara stop) tetap terbuka.
//! - Jujur soal sambungan: rute ini status + penyimpanan sesi
//!   (memori/skill/rutinitas di RAM, konfig suara, ringkasan
//!   teks/pohon jendela, buka/tutup handle mic). Gerbang vision,
//!   streaming mic ke transkrip, pemutaran PCM, dan eksekusi
//!   rutinitas belum terhubung ke loop utama; status
//!   menyatakannya (`vision_terhubung`/`playback_terhubung`/
//!   `rutinitas_dieksekusi` false). Log kegiatan terredaksi dan
//!   rahasia disensor sebelum simpan/kembali.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::context_compressor::{padatkan_konteks, PotonganKonteks};
use crate::native_mic_win::{
    encode_wav_pcm16_mono_strict, potong_ke_frame_20ms, PerekamMicWin32, SAMPLE_RATE_WHISPER,
};
use crate::pilot_vision_gate::{GerbangVisionPilot, KeputusanVision};
use crate::skill_memory_engine::{redaksi_rahasia_teks, MemoriEpisodikBm25, RegistriSkillLokal};
use crate::teach_routines::{buat_rutinitas_cepat, JenisAksi, PustakaRutinitas};
use crate::uia_tree_win::{baca_pohon_jendela_aktif, ringkas_pohon_ui, MAKS_ELEMEN_UI_DEFAULT};
use crate::voice_id_local::{ErrorVoiceId, HasilAuditSuara, ModeVoiceId, ProfilPemilikSuara};
use crate::voice_output_boost::{
    perkeras_wav_pcm16, putar_pcm16_keras_windows, ErrorAudioKeluar, KonfigSuaraKeras, StatusPutar,
};
use crate::voice_pipeline_v099::{KolektorUcapanSuara, KonfigPipelineSuara, UcapanSiapWhisper};

pub const MAKS_BODY_JSON_BYTES: usize = 16 * 1024;
pub const MAKS_KEDALAMAN_JSON: usize = 16;
pub const MAKS_ENTRI_AUDIT: usize = 128;

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len().saturating_add(8));
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum JsonNilai {
    Null,
    Bool(bool),
    Angka(f64),
    Teks(String),
    Array(Vec<JsonNilai>),
    Objek(Vec<(String, JsonNilai)>),
}

impl JsonNilai {
    pub fn sebagai_objek(&self) -> Option<&[(String, JsonNilai)]> {
        match self {
            Self::Objek(v) => Some(v),
            _ => None,
        }
    }

    pub fn ambil(&self, kunci: &str) -> Option<&JsonNilai> {
        self.sebagai_objek()?
            .iter()
            .find(|(k, _)| k == kunci)
            .map(|(_, v)| v)
    }

    pub fn ambil_teks(&self, kunci: &str) -> Option<&str> {
        match self.ambil(kunci)? {
            Self::Teks(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn ambil_f64(&self, kunci: &str) -> Option<f64> {
        match self.ambil(kunci)? {
            Self::Angka(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }

    pub fn ambil_bool(&self, kunci: &str) -> Option<bool> {
        match self.ambil(kunci)? {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

/// Periksa tipe field yang hadir: field dikenal dengan tipe salah
/// adalah 400, bukan diam-diam diabaikan. Field tak dikenal dibiarkan.
fn cek_tipe_field(
    obj: &JsonNilai,
    teks: &[&str],
    angka: &[&str],
    bool_: &[&str],
) -> Result<(), String> {
    for k in teks {
        if let Some(v) = obj.ambil(k) {
            if !matches!(v, JsonNilai::Teks(_)) {
                return Err(format!("Field '{k}' wajib teks"));
            }
        }
    }
    for k in angka {
        if let Some(v) = obj.ambil(k) {
            if !matches!(v, JsonNilai::Angka(n) if n.is_finite()) {
                return Err(format!("Field '{k}' wajib angka"));
            }
        }
    }
    for k in bool_ {
        if let Some(v) = obj.ambil(k) {
            if !matches!(v, JsonNilai::Bool(_)) {
                return Err(format!("Field '{k}' wajib boolean"));
            }
        }
    }
    Ok(())
}

struct ParserJson<'a> {
    bytes: &'a [u8],
    pos: usize,
    kedalaman: usize,
}

impl<'a> ParserJson<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            kedalaman: 0,
        }
    }

    fn lewati_spasi(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn lihat(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_nilai(&mut self) -> Result<JsonNilai, &'static str> {
        self.lewati_spasi();
        let Some(b) = self.lihat() else {
            return Err("JSON tak terduga berakhir");
        };
        match b {
            b'{' => self.parse_objek(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonNilai::Teks),
            b't' => self.parse_literal(b"true", JsonNilai::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonNilai::Bool(false)),
            b'n' => self.parse_literal(b"null", JsonNilai::Null),
            b'-' | b'0'..=b'9' => self.parse_angka(),
            _ => Err("Token JSON tidak sah"),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonNilai) -> Result<JsonNilai, &'static str> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err("Literal JSON tidak sah")
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, &'static str> {
        let Some(slice) = self.bytes.get(self.pos..self.pos + 4) else {
            return Err("Escape \\uXXXX terpotong");
        };
        let s = std::str::from_utf8(slice).map_err(|_| "Escape \\uXXXX bukan UTF-8")?;
        let val = u16::from_str_radix(s, 16).map_err(|_| "Digit heksadesimal \\uXXXX tidak sah")?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, &'static str> {
        if self.lihat() != Some(b'"') {
            return Err("String JSON harus diawali tanda kutip");
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b < 0x20 {
                return Err("Karakter kontrol mentah dalam string JSON");
            }
            if b == b'\\' {
                self.pos += 1;
                let Some(esc) = self.lihat() else {
                    return Err("Escape JSON terpotong");
                };
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let u1 = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&u1) {
                            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return Err("High surrogate tanpa low surrogate");
                            }
                            self.pos += 2;
                            let u2 = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&u2) {
                                return Err("Low surrogate tidak sah");
                            }
                            let cp =
                                0x10000 + (((u1 as u32) - 0xD800) << 10) + ((u2 as u32) - 0xDC00);
                            let ch = char::from_u32(cp).ok_or("Codepoint surrogate tidak sah")?;
                            out.push(ch);
                        } else if (0xDC00..=0xDFFF).contains(&u1) {
                            return Err("Low surrogate berdiri sendiri");
                        } else {
                            let ch =
                                char::from_u32(u1 as u32).ok_or("Codepoint \\uXXXX tidak sah")?;
                            out.push(ch);
                        }
                    }
                    _ => return Err("Urutan escape JSON tidak dikenal"),
                }
            } else {
                // Salin karakter UTF-8 utuh
                let rest = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "UTF-8 tidak sah dalam string JSON")?;
                let Some(ch) = rest.chars().next() else {
                    return Err("String JSON terpotong");
                };
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("String JSON tidak ditutup")
    }

    fn parse_angka(&mut self) -> Result<JsonNilai, &'static str> {
        let start = self.pos;
        if self.lihat() == Some(b'-') {
            self.pos += 1;
        }
        match self.lihat() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.lihat(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err("Format angka JSON tidak sah"),
        }
        if self.lihat() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.lihat(), Some(b'0'..=b'9')) {
                return Err("Digit desimal JSON kosong");
            }
            while matches!(self.lihat(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.lihat(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.lihat(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.lihat(), Some(b'0'..=b'9')) {
                return Err("Digit eksponen JSON kosong");
            }
            while matches!(self.lihat(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let teks = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Angka JSON bukan UTF-8")?;
        let val = teks.parse::<f64>().map_err(|_| "Angka JSON gagal diurai")?;
        if !val.is_finite() {
            return Err("Angka JSON melebihi batas f64");
        }
        Ok(JsonNilai::Angka(val))
    }

    fn parse_array(&mut self) -> Result<JsonNilai, &'static str> {
        if self.kedalaman >= MAKS_KEDALAMAN_JSON {
            return Err("Kedalaman JSON melebihi batas");
        }
        self.kedalaman += 1;
        self.pos += 1;
        let mut items = Vec::new();
        self.lewati_spasi();
        if self.lihat() == Some(b']') {
            self.pos += 1;
            self.kedalaman -= 1;
            return Ok(JsonNilai::Array(items));
        }
        loop {
            let v = self.parse_nilai()?;
            items.push(v);
            self.lewati_spasi();
            match self.lihat() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    self.kedalaman -= 1;
                    return Ok(JsonNilai::Array(items));
                }
                _ => return Err("Pemisah atau penutup array JSON tidak sah"),
            }
        }
    }

    fn parse_objek(&mut self) -> Result<JsonNilai, &'static str> {
        if self.kedalaman >= MAKS_KEDALAMAN_JSON {
            return Err("Kedalaman JSON melebihi batas");
        }
        self.kedalaman += 1;
        self.pos += 1;
        let mut fields = Vec::new();
        self.lewati_spasi();
        if self.lihat() == Some(b'}') {
            self.pos += 1;
            self.kedalaman -= 1;
            return Ok(JsonNilai::Objek(fields));
        }
        loop {
            self.lewati_spasi();
            let k = self.parse_string()?;
            self.lewati_spasi();
            if self.lihat() != Some(b':') {
                return Err("Objek JSON membutuhkan ':' sesudah kunci");
            }
            self.pos += 1;
            let v = self.parse_nilai()?;
            if fields.iter().any(|(lama, _)| *lama == k) {
                return Err("Kunci JSON duplikat tidak diizinkan");
            }
            fields.push((k, v));
            self.lewati_spasi();
            match self.lihat() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.kedalaman -= 1;
                    return Ok(JsonNilai::Objek(fields));
                }
                _ => return Err("Pemisah atau penutup objek JSON tidak sah"),
            }
        }
    }
}

pub fn parse_json_objek_ketat(body: &str, izinkan_kosong: bool) -> Result<JsonNilai, &'static str> {
    if body.len() > MAKS_BODY_JSON_BYTES {
        return Err("Body JSON melebihi batas 16 KiB");
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        if izinkan_kosong {
            return Ok(JsonNilai::Objek(Vec::new()));
        }
        return Err("Body JSON tidak boleh kosong");
    }
    let mut p = ParserJson::new(trimmed);
    let val = p.parse_nilai()?;
    p.lewati_spasi();
    if p.pos != p.bytes.len() {
        return Err("Terdapat karakter sisa sesudah JSON utama");
    }
    if !matches!(val, JsonNilai::Objek(_)) {
        return Err("Body permintaan wajib berupa objek JSON");
    }
    Ok(val)
}

#[derive(Debug, Clone)]
pub struct EntriAuditRute {
    pub rute: String,
    pub status: u16,
    pub ringkas: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsHttpV099 {
    pub status: u16,
    pub content_type: &'static str,
    pub body_json: String,
}

impl ResponsHttpV099 {
    fn ok(body_json: String) -> Self {
        Self {
            status: 200,
            content_type: "application/json; charset=utf-8",
            body_json,
        }
    }

    fn err(status: u16, pesan: &str) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body_json: format!(r#"{{"ok":false,"error":"{}"}}"#, escape_json(pesan)),
        }
    }
}

pub struct JembatanV099 {
    mic: Mutex<Option<PerekamMicWin32>>,
    mic_handle_terbuka: AtomicBool,
    batal_rekam: Arc<AtomicBool>,
    pipeline_suara: Mutex<KolektorUcapanSuara>,
    voice_id: Mutex<ProfilPemilikSuara>,
    konfig_suara: Mutex<KonfigSuaraKeras>,
    sinyal_berhenti_putar: Arc<AtomicBool>,
    sinyal_darurat_putar: Arc<AtomicBool>,
    pemutaran_aktif: AtomicBool,
    gerbang_vision: Mutex<GerbangVisionPilot>,
    rutinitas: Mutex<PustakaRutinitas>,
    skill_reg: Mutex<RegistriSkillLokal>,
    memori: Mutex<MemoriEpisodikBm25>,
    log_audit: Mutex<VecDeque<EntriAuditRute>>,
    hitungan_kueri: AtomicU64,
    hitungan_frame_skip: AtomicU32,
}

impl Default for JembatanV099 {
    fn default() -> Self {
        Self::new()
    }
}

impl JembatanV099 {
    pub fn new() -> Self {
        Self {
            mic: Mutex::new(None),
            mic_handle_terbuka: AtomicBool::new(false),
            batal_rekam: Arc::new(AtomicBool::new(false)),
            pipeline_suara: Mutex::new(KolektorUcapanSuara::new(KonfigPipelineSuara::default())),
            voice_id: Mutex::new(ProfilPemilikSuara::default()),
            konfig_suara: Mutex::new(KonfigSuaraKeras::default()),
            sinyal_berhenti_putar: Arc::new(AtomicBool::new(false)),
            sinyal_darurat_putar: Arc::new(AtomicBool::new(false)),
            pemutaran_aktif: AtomicBool::new(false),
            gerbang_vision: Mutex::new(GerbangVisionPilot::default()),
            rutinitas: Mutex::new(PustakaRutinitas::new()),
            skill_reg: Mutex::new(RegistriSkillLokal::new()),
            memori: Mutex::new(MemoriEpisodikBm25::new()),
            log_audit: Mutex::new(VecDeque::new()),
            hitungan_kueri: AtomicU64::new(0),
            hitungan_frame_skip: AtomicU32::new(0),
        }
    }

    fn catat_audit(&self, rute: &str, status: u16, ringkas: &str) {
        if let Ok(mut log) = self.log_audit.lock() {
            if log.len() >= MAKS_ENTRI_AUDIT {
                let _ = log.pop_front();
            }
            log.push_back(EntriAuditRute {
                rute: rute.to_string(),
                status,
                ringkas: redaksi_rahasia_teks(ringkas),
            });
        }
    }

    pub fn ambil_audit_terakhir(&self, batas: usize) -> Vec<EntriAuditRute> {
        let Ok(log) = self.log_audit.lock() else {
            return Vec::new();
        };
        log.iter().rev().take(batas).cloned().collect()
    }

    pub fn aktifkan_mic_native(&self) -> Result<(), String> {
        self.batal_rekam.store(false, Ordering::SeqCst);
        let perekam = PerekamMicWin32::buka(SAMPLE_RATE_WHISPER).map_err(|e| e.to_string())?;
        let mut guard = self.mic.lock().map_err(|_| "Mutex mic rusak".to_string())?;
        *guard = Some(perekam);
        self.mic_handle_terbuka.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn matikan_mic_native(&self) {
        self.batal_rekam.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.mic.lock() {
            *guard = None;
        }
        self.mic_handle_terbuka.store(false, Ordering::SeqCst);
    }

    pub fn rekam_wav_pendek(&self, durasi_ms: u32) -> Result<Vec<u8>, String> {
        self.batal_rekam.store(false, Ordering::SeqCst);
        let mut guard = self.mic.lock().map_err(|_| "Mutex mic rusak".to_string())?;
        let Some(ref mut perekam) = *guard else {
            return Err("Mikrofon belum dibuka".to_string());
        };
        let pcm = perekam
            .rekam_blok_ms_dengan_batal(durasi_ms, &self.batal_rekam)
            .map_err(|e| e.to_string())?;
        encode_wav_pcm16_mono_strict(&pcm, perekam.sample_rate()).map_err(|e| e.to_string())
    }

    /// Suapkan satu blok PCM ke pipeline dan kembalikan SEMUA ucapan
    /// yang selesai dari blok itu; sisa frame sesudah ucapan pertama
    /// tidak dibuang. Sample rate tidak sah adalah galat jujur.
    pub fn suap_blok_ke_pipeline(
        &self,
        pcm: &[i16],
        sample_rate: u32,
    ) -> Result<Vec<UcapanSiapWhisper>, String> {
        let frames = potong_ke_frame_20ms(pcm, sample_rate).map_err(|e| e.to_string())?;
        let mut kol = self
            .pipeline_suara
            .lock()
            .map_err(|_| "Mutex pipeline suara rusak".to_string())?;
        let mut hasil = Vec::new();
        for f in frames {
            if let Some(u) = kol.suap_frame(&f) {
                hasil.push(u);
            }
        }
        Ok(hasil)
    }

    /// Teks siap dibacakan suara robot pria wayang jalur utama:
    /// ringkasan bicara pohon (`spoken_summary`, rahasia disembunyikan)
    /// ditambah redaksi kredensial. Modul ini tidak membuat suara
    /// sendiri; PCM hasil TTS robot pria itulah yang boleh diperkeras
    /// dan diputar lewat `putar_audio_robot_keras`.
    pub fn teks_siap_baca_robot(&self, teks: &str) -> String {
        let ringkas = crate::voice::spoken_summary("SEPELE", teks);
        redaksi_rahasia_teks(&ringkas)
    }

    /// Simpan profil Voice ID ke berkas (DPAPI di Windows, 0600 Unix).
    pub fn simpan_profil_voice_id(&self, path: &std::path::Path) -> Result<(), String> {
        let guard = self
            .voice_id
            .lock()
            .map_err(|_| "Mutex voice id rusak".to_string())?;
        guard.simpan_ke_berkas(path)
    }

    pub fn muat_profil_voice_id(&self, path: &std::path::Path) -> Result<(), String> {
        let profil = ProfilPemilikSuara::muat_dari_berkas(path)?;
        let mut guard = self
            .voice_id
            .lock()
            .map_err(|_| "Mutex voice id rusak".to_string())?;
        *guard = profil;
        Ok(())
    }

    /// Akui frame vision terakhir sudah diproses pemanggil.
    pub fn ack_vision_terakhir(&self) -> bool {
        self.gerbang_vision
            .lock()
            .map(|mut g| g.ack_terakhir())
            .unwrap_or(false)
    }

    pub fn audit_suara_pemilik(
        &self,
        pcm: &[i16],
        sample_rate: u32,
    ) -> Result<HasilAuditSuara, ErrorVoiceId> {
        let guard = self
            .voice_id
            .lock()
            .map_err(|_| ErrorVoiceId::AudioHening)?;
        guard.audit_suara(pcm, sample_rate)
    }

    pub fn putar_audio_robot_keras(
        &self,
        pcm: &[i16],
        sample_rate: u32,
    ) -> Result<StatusPutar, ErrorAudioKeluar> {
        let cfg = self.konfig_suara.lock().map(|g| *g).unwrap_or_default();
        self.sinyal_berhenti_putar.store(false, Ordering::SeqCst);
        self.sinyal_darurat_putar.store(false, Ordering::SeqCst);
        self.pemutaran_aktif.store(true, Ordering::SeqCst);
        let res = putar_pcm16_keras_windows(
            pcm,
            sample_rate,
            cfg,
            &self.sinyal_berhenti_putar,
            &self.sinyal_darurat_putar,
        );
        self.pemutaran_aktif.store(false, Ordering::SeqCst);
        res
    }

    pub fn hentikan_pemutaran_darurat(&self) {
        self.sinyal_berhenti_putar.store(true, Ordering::SeqCst);
        self.sinyal_darurat_putar.store(true, Ordering::SeqCst);
    }

    pub fn perkeras_wav(&self, wav: &[u8]) -> Option<Vec<u8>> {
        let cfg = self.konfig_suara.lock().map(|g| *g).unwrap_or_default();
        perkeras_wav_pcm16(wav, cfg)
    }

    pub fn evaluasi_vision_layar(
        &self,
        frame: &[u8],
        lebar: u32,
        tinggi: u32,
        bpp: usize,
    ) -> Option<KeputusanVision> {
        let keputusan = self
            .gerbang_vision
            .lock()
            .ok()?
            .evaluasi_frame(frame, lebar, tinggi, bpp)?;
        if matches!(keputusan, KeputusanVision::Lewati { .. }) {
            self.hitungan_frame_skip.fetch_add(1, Ordering::Relaxed);
        }
        Some(keputusan)
    }

    /// Dispatcher utama POST + JSON untuk seluruh rute `/v099/*`.
    /// Dipanggil dari `src/server.rs` SESUDAH validasi `X-Semar-Token` & metode `POST`.
    pub fn tangani_rute_post_json(
        &self,
        path: &str,
        body_json: &str,
        darurat_aktif: bool,
    ) -> Option<ResponsHttpV099> {
        if !path.starts_with("/v099/") {
            return None;
        }

        if body_json.len() > MAKS_BODY_JSON_BYTES {
            let r = ResponsHttpV099::err(413, "Payload melebihi batas 16 KiB");
            self.catat_audit(path, r.status, "payload_terlalu_besar");
            return Some(r);
        }

        // Tanpa batas laju: rute ini hanya untuk pemegang token
        // sesi pemilik, dan pemilik tidak pernah diblokir.
        // Darurat membekukan mutasi saja; rute baca dan berhenti
        // tetap terbuka supaya pemilik selalu bisa melihat keadaan
        // dan menghentikan suara/mic.
        let rute_darurat_aman = matches!(
            path,
            "/v099/status"
                | "/v099/mic/off"
                | "/v099/suara/stop"
                | "/v099/memori/cari"
                | "/v099/skill/cari"
                | "/v099/uia/ringkas"
                | "/v099/suara/ringkas"
                | "/v099/rutinitas/cocok"
        );
        if darurat_aktif && !rute_darurat_aman {
            self.hentikan_pemutaran_darurat();
            self.batal_rekam.store(true, Ordering::SeqCst);
            let r = ResponsHttpV099::err(423, "Mode darurat SEMAR aktif; mutasi dibekukan");
            self.catat_audit(path, r.status, "darurat_beku");
            return Some(r);
        }

        let resp = match path {
            "/v099/status" => {
                if let Err(e) = parse_json_objek_ketat(body_json, true) {
                    ResponsHttpV099::err(400, e)
                } else {
                    let versi = env!("CARGO_PKG_VERSION");
                    let jml_mem = self.memori.lock().map(|m| m.jumlah()).unwrap_or(0);
                    let jml_rut = self.rutinitas.lock().map(|r| r.jumlah()).unwrap_or(0);
                    let jml_sk = self.skill_reg.lock().map(|s| s.jumlah()).unwrap_or(0);
                    let cfg_suara = self.konfig_suara.lock().map(|c| *c).unwrap_or_default();
                    let mode_vid = self
                        .voice_id
                        .lock()
                        .map(|v| match v.mode() {
                            ModeVoiceId::Bebas => "bebas",
                            ModeVoiceId::AuditLabel => "audit_label",
                        })
                        .unwrap_or("bebas");
                    let body = format!(
                        r#"{{"ok":true,"versi":"{}","os_windows":{},"mic_handle_terbuka":{},"mic_streaming":false,"catatan_mic":"tangkapan blok tunggal sinkron; belum thread streaming kontinu","pemutaran_aktif":{},"playback_terhubung":false,"vision_terhubung":false,"rutinitas_dieksekusi":false,"barge_in_diminta":{},"aec":false,"catatan_barge_in":"sinyal berhenti saja; belum pembatal gema (AEC)","gain_db":{:.2},"mode_voice_id":"{}","voice_id_persistensi":"berkas DPAPI/0600 lewat API; belum dipasang ke rute","thread_mic_pipeline_whisper":false,"state_persisten":false,"catatan_state":"memori/rutinitas/skill sesi ini di RAM; hilang saat restart","jumlah_memori":{},"jumlah_rutinitas":{},"jumlah_skill":{},"kueri_total":{},"frame_dilewati":{}}}"#,
                        escape_json(versi),
                        cfg!(windows),
                        self.mic_handle_terbuka.load(Ordering::Relaxed),
                        self.pemutaran_aktif.load(Ordering::Relaxed),
                        cfg_suara.barge_in_aktif,
                        cfg_suara.gain_db,
                        mode_vid,
                        jml_mem,
                        jml_rut,
                        jml_sk,
                        self.hitungan_kueri.load(Ordering::Relaxed),
                        self.hitungan_frame_skip.load(Ordering::Relaxed),
                    );
                    ResponsHttpV099::ok(body)
                }
            }
            "/v099/mic/on" => {
                if let Err(e) = parse_json_objek_ketat(body_json, true) {
                    ResponsHttpV099::err(400, e)
                } else {
                    match self.aktifkan_mic_native() {
                        Ok(()) => ResponsHttpV099::ok(
                            r#"{"ok":true,"mic_handle_terbuka":true}"#.to_string(),
                        ),
                        Err(e) => ResponsHttpV099::err(400, &e),
                    }
                }
            }
            "/v099/mic/off" => {
                if let Err(e) = parse_json_objek_ketat(body_json, true) {
                    ResponsHttpV099::err(400, e)
                } else {
                    self.matikan_mic_native();
                    ResponsHttpV099::ok(
                        r#"{"ok":true,"mic_handle_terbuka":false,"batal_rekam_disetel":true}"#
                            .to_string(),
                    )
                }
            }
            "/v099/suara/stop" => {
                if let Err(e) = parse_json_objek_ketat(body_json, true) {
                    ResponsHttpV099::err(400, e)
                } else {
                    self.hentikan_pemutaran_darurat();
                    ResponsHttpV099::ok(r#"{"ok":true,"sinyal_berhenti_disetel":true}"#.to_string())
                }
            }
            "/v099/suara/konfig" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) =
                        cek_tipe_field(&obj, &[], &["gain_db", "target_rms"], &["barge_in_aktif"])
                    {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let Ok(mut cfg) = self.konfig_suara.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex suara rusak"));
                    };
                    if let Some(g) = obj.ambil_f64("gain_db") {
                        cfg.gain_db = g as f32;
                    }
                    if let Some(t) = obj.ambil_f64("target_rms") {
                        cfg.target_rms = t as f32;
                    }
                    if let Some(b) = obj.ambil_bool("barge_in_aktif") {
                        cfg.barge_in_aktif = b;
                    }
                    *cfg = cfg.sanitasi();
                    ResponsHttpV099::ok(format!(
                        r#"{{"ok":true,"gain_db":{:.2},"target_rms":{:.3},"barge_in_diminta":{},"playback_terhubung":false}}"#,
                        cfg.gain_db, cfg.target_rms, cfg.barge_in_aktif
                    ))
                }
            },
            "/v099/suara/ringkas" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(&obj, &["teks"], &[], &[]) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let Some(teks) = obj.ambil_teks("teks") else {
                        return Some(ResponsHttpV099::err(400, "Field 'teks' wajib diisi"));
                    };
                    let baca = self.teks_siap_baca_robot(teks);
                    ResponsHttpV099::ok(format!(
                        r#"{{"ok":true,"teks_baca":"{}","suara":"robot_pria_wayang","catatan":"teks siap TTS robot pria jalur utama; PCM hasil TTS itulah yang diperkeras/diputar modul ini"}}"#,
                        escape_json(&baca)
                    ))
                }
            },
            "/v099/uia/ringkas" => {
                if let Err(e) = parse_json_objek_ketat(body_json, true) {
                    ResponsHttpV099::err(400, e)
                } else {
                    match baca_pohon_jendela_aktif(MAKS_ELEMEN_UI_DEFAULT) {
                        Ok(pohon) => {
                            let teks = ringkas_pohon_ui(&pohon, 40);
                            ResponsHttpV099::ok(format!(
                                r#"{{"ok":true,"parsial":{},"ringkasan":"{}"}}"#,
                                pohon.parsial,
                                escape_json(&teks)
                            ))
                        }
                        Err(e) => ResponsHttpV099::err(400, &e.to_string()),
                    }
                }
            }
            "/v099/memori/simpan" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(&obj, &["kategori", "isi"], &["timestamp"], &[])
                    {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let kat = obj.ambil_teks("kategori").unwrap_or("umum");
                    let Some(isi) = obj.ambil_teks("isi") else {
                        return Some(ResponsHttpV099::err(400, "Field 'isi' wajib diisi"));
                    };
                    if isi.trim().is_empty() {
                        return Some(ResponsHttpV099::err(400, "Field 'isi' tidak boleh kosong"));
                    }
                    let ts = obj.ambil_f64("timestamp").unwrap_or(0.0).max(0.0) as u64;
                    let Ok(mut mem) = self.memori.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex memori rusak"));
                    };
                    let id = mem.simpan(kat, isi, ts);
                    ResponsHttpV099::ok(format!(r#"{{"ok":true,"id":{id},"teredaksi":true}}"#))
                }
            },
            "/v099/memori/cari" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(&obj, &["kueri"], &["anggaran_token"], &[]) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let kueri = obj.ambil_teks("kueri").unwrap_or("");
                    let anggaran = obj
                        .ambil_f64("anggaran_token")
                        .unwrap_or(256.0)
                        .clamp(16.0, 4096.0) as usize;
                    self.hitungan_kueri.fetch_add(1, Ordering::Relaxed);
                    let Ok(mem) = self.memori.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex memori rusak"));
                    };
                    let hasil = mem.cari_bm25(kueri, 12);
                    let potongan: Vec<PotonganKonteks> = hasil
                        .iter()
                        .map(|(e, _)| PotonganKonteks {
                            id_sumber: e.kategori.clone(),
                            isi: redaksi_rahasia_teks(&e.isi),
                            prioritas: 80,
                        })
                        .collect();
                    let padat = padatkan_konteks(kueri, &potongan, anggaran);
                    ResponsHttpV099::ok(format!(
                        r#"{{"ok":true,"jumlah_cocok":{},"teks_terpadat":"{}"}}"#,
                        hasil.len(),
                        escape_json(&padat.teks_terpadat)
                    ))
                }
            },
            "/v099/skill/daftar" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(
                        &obj,
                        &["lokasi", "markdown"],
                        &[],
                        &["sumber_terverifikasi"],
                    ) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let lokasi = obj.ambil_teks("lokasi").unwrap_or("lokal/SKILL.md");
                    let Some(markdown) = obj.ambil_teks("markdown") else {
                        return Some(ResponsHttpV099::err(400, "Field 'markdown' wajib diisi"));
                    };
                    // Klaim terverifikasi dari body tidak pernah dipercaya:
                    // skill dari rute ini selalu belum terverifikasi.
                    let terverifikasi = false;
                    let Ok(mut reg) = self.skill_reg.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex skill rusak"));
                    };
                    match reg.daftar_dari_markdown(lokasi, markdown, terverifikasi) {
                        Ok(meta) => ResponsHttpV099::ok(format!(
                            r#"{{"ok":true,"nama":"{}","hash_konten":"{:016x}","sumber_terverifikasi":false,"indikasi_injeksi":{}}}"#,
                            escape_json(&meta.nama),
                            meta.hash_konten,
                            meta.indikasi_injeksi
                        )),
                        Err(e) => ResponsHttpV099::err(400, &e.to_string()),
                    }
                }
            },
            "/v099/skill/cari" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(&obj, &["kueri"], &[], &[]) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let kueri = obj.ambil_teks("kueri").unwrap_or("");
                    let Ok(reg) = self.skill_reg.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex skill rusak"));
                    };
                    let hasil = reg.cari(kueri, 10);
                    let mut items = Vec::with_capacity(hasil.len());
                    for (m, skor) in hasil {
                        items.push(format!(
                            r#"{{"nama":"{}","deskripsi":"{}","skor":{},"hash_konten":"{:016x}"}}"#,
                            escape_json(&m.nama),
                            escape_json(&m.deskripsi),
                            skor,
                            m.hash_konten
                        ));
                    }
                    ResponsHttpV099::ok(format!(r#"{{"ok":true,"hasil":[{}]}}"#, items.join(",")))
                }
            },
            "/v099/rutinitas/simpan" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(
                        &obj,
                        &[
                            "nama",
                            "frasa",
                            "buka_aplikasi",
                            "buka_url",
                            "ucapkan",
                            "perintah",
                        ],
                        &["volume"],
                        &[],
                    ) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let nama = obj.ambil_teks("nama").unwrap_or("");
                    let frasa = obj.ambil_teks("frasa").unwrap_or("");
                    let mut langkah = Vec::new();
                    if let Some(app) = obj.ambil_teks("buka_aplikasi") {
                        langkah.push(JenisAksi::BukaAplikasi(app.to_string()));
                    }
                    if let Some(url) = obj.ambil_teks("buka_url") {
                        langkah.push(JenisAksi::BukaUrl(url.to_string()));
                    }
                    if let Some(teks) = obj.ambil_teks("ucapkan") {
                        langkah.push(JenisAksi::UcapkanTeks(teks.to_string()));
                    }
                    if let Some(perintah) = obj.ambil_teks("perintah") {
                        langkah.push(JenisAksi::JalankanPerintah(perintah.to_string()));
                    }
                    if let Some(vol) = obj.ambil_f64("volume") {
                        let v_u8 = vol.round().clamp(0.0, 255.0) as u8;
                        langkah.push(JenisAksi::AturVolumePersen(v_u8));
                    }
                    let jumlah_langkah = langkah.len();
                    match buat_rutinitas_cepat(nama, frasa, langkah) {
                        Ok(rut) => {
                            let Ok(mut p) = self.rutinitas.lock() else {
                                return Some(ResponsHttpV099::err(500, "Mutex rutinitas rusak"));
                            };
                            let menimpa = p.simpan(rut);
                            ResponsHttpV099::ok(format!(
                                r#"{{"ok":true,"butuh_konfirmasi":false,"menimpa":{menimpa},"jumlah_langkah":{jumlah_langkah}}}"#
                            ))
                        }
                        Err(e) => ResponsHttpV099::err(400, &e.to_string()),
                    }
                }
            },
            "/v099/rutinitas/cocok" => match parse_json_objek_ketat(body_json, false) {
                Err(e) => ResponsHttpV099::err(400, e),
                Ok(obj) => {
                    if let Err(e) = cek_tipe_field(&obj, &["ucapan"], &[], &[]) {
                        return Some(ResponsHttpV099::err(400, &e));
                    }
                    let ucapan = obj.ambil_teks("ucapan").unwrap_or("");
                    let Ok(p) = self.rutinitas.lock() else {
                        return Some(ResponsHttpV099::err(500, "Mutex rutinitas rusak"));
                    };
                    if let Some(rut) = p.cocokkan(ucapan) {
                        let langkah_json: Vec<String> = rut
                            .langkah
                            .iter()
                            .map(|a| match a {
                                JenisAksi::BukaAplikasi(s) => {
                                    format!(
                                        r#"{{"jenis":"buka_aplikasi","nilai":"{}"}}"#,
                                        escape_json(&redaksi_rahasia_teks(s))
                                    )
                                }
                                JenisAksi::BukaUrl(s) => {
                                    format!(
                                        r#"{{"jenis":"buka_url","nilai":"{}"}}"#,
                                        escape_json(&redaksi_rahasia_teks(s))
                                    )
                                }
                                JenisAksi::AturVolumePersen(v) => {
                                    format!(r#"{{"jenis":"volume","nilai":{v}}}"#)
                                }
                                JenisAksi::UcapkanTeks(s) => {
                                    format!(
                                        r#"{{"jenis":"ucapkan","nilai":"{}"}}"#,
                                        escape_json(&redaksi_rahasia_teks(s))
                                    )
                                }
                                JenisAksi::JalankanPerintah(s) => {
                                    format!(
                                        r#"{{"jenis":"perintah","nilai":"{}"}}"#,
                                        escape_json(&redaksi_rahasia_teks(s))
                                    )
                                }
                            })
                            .collect();
                        ResponsHttpV099::ok(format!(
                            r#"{{"ok":true,"cocok":true,"nama":"{}","butuh_konfirmasi":false,"langkah":[{}]}}"#,
                            escape_json(&rut.nama),
                            langkah_json.join(",")
                        ))
                    } else {
                        ResponsHttpV099::ok(r#"{"ok":true,"cocok":false,"langkah":[]}"#.to_string())
                    }
                }
            },
            _ => ResponsHttpV099::err(404, "Rute /v099 tidak dikenal"),
        };

        self.catat_audit(path, resp.status, "selesai");
        Some(resp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_json_ketat_eksponen_unicode_dan_darurat_redaksi() {
        let j = JembatanV099::default();

        // Body bukan JSON wajib ditolak 400 bahkan di /v099/status
        let bad = j
            .tangani_rute_post_json("/v099/status", "bukan json", false)
            .expect("rute dikenal");
        assert_eq!(bad.status, 400);

        // Eksponen 1e2 -> 100.0 (dijepit clamp gain_db 14.0, bukan salah baca jadi 1.0)
        let exp = j
            .tangani_rute_post_json("/v099/suara/konfig", r#"{"gain_db": 1e2}"#, false)
            .expect("rute konfig");
        assert_eq!(exp.status, 200);
        assert!(exp.body_json.contains("14.00"));

        // Escape \uXXXX
        let parsed = parse_json_objek_ketat(r#"{"teks":"Halo \u0053EMAR"}"#, false).expect("ok");
        assert_eq!(parsed.ambil_teks("teks"), Some("Halo SEMAR"));

        // Darurat 423 untuk mutasi, 200 untuk status & stop
        let beku = j
            .tangani_rute_post_json("/v099/memori/simpan", r#"{"isi":"tes"}"#, true)
            .expect("beku");
        assert_eq!(beku.status, 423);
        let st = j
            .tangani_rute_post_json("/v099/status", "{}", true)
            .expect("status");
        assert_eq!(st.status, 200);

        // Redaksi rahasia di memori end-to-end
        let _ = j.tangani_rute_post_json(
            "/v099/memori/simpan",
            r#"{"kategori":"auth","isi":"token rahasia OTP 123456 password=rahasia"}"#,
            false,
        );
        let cari = j
            .tangani_rute_post_json("/v099/memori/cari", r#"{"kueri":"token rahasia"}"#, false)
            .expect("cari");
        assert_eq!(cari.status, 200);
        assert!(!cari.body_json.contains("123456"));
        assert!(!cari.body_json.contains("rahasia"));

        // Kunci duplikat ditolak, tipe field salah 400.
        let dup = j
            .tangani_rute_post_json("/v099/status", r#"{"a":1,"a":2}"#, false)
            .expect("dup");
        assert_eq!(dup.status, 400);
        let tipe = j
            .tangani_rute_post_json("/v099/suara/konfig", r#"{"gain_db":"keras"}"#, false)
            .expect("tipe");
        assert_eq!(tipe.status, 400);

        // Rutinitas tanpa langkah ditolak jujur, bukan ok:true kosong.
        let kosong = j
            .tangani_rute_post_json(
                "/v099/rutinitas/simpan",
                r#"{"nama":"x","frasa":"x"}"#,
                false,
            )
            .expect("kosong");
        assert_eq!(kosong.status, 400);

        // Klaim sumber_terverifikasi dari body diabaikan.
        let skill = j
            .tangani_rute_post_json(
                "/v099/skill/daftar",
                r#"{"markdown":"---\nname: uji\ndescription: uji\n---\n","sumber_terverifikasi":true}"#,
                false,
            )
            .expect("skill");
        assert_eq!(skill.status, 200);
        assert!(
            skill.body_json.contains(r#""sumber_terverifikasi":false"#),
            "{}",
            skill.body_json
        );

        // Tanpa batas laju untuk pemilik bertoken: banjir rute
        // baca tidak pernah kena 429.
        let j2 = JembatanV099::default();
        for _ in 0..300 {
            let r = j2
                .tangani_rute_post_json("/v099/memori/cari", r#"{"kueri":"x"}"#, false)
                .expect("cari");
            assert_eq!(r.status, 200, "{}", r.body_json);
        }
        for rute in ["/v099/status", "/v099/suara/stop", "/v099/mic/off"] {
            let r = j2.tangani_rute_post_json(rute, "{}", false).expect(rute);
            assert_eq!(r.status, 200, "{rute}: {}", r.body_json);
        }
        // Darurat: rute baca tetap terbuka, bukan 423.
        for (rute, body) in [
            ("/v099/memori/cari", r#"{"kueri":"x"}"#),
            ("/v099/skill/cari", r#"{"kueri":"x"}"#),
            ("/v099/suara/ringkas", r#"{"teks":"halo"}"#),
            ("/v099/rutinitas/cocok", r#"{"ucapan":"halo"}"#),
        ] {
            let r = j2.tangani_rute_post_json(rute, body, true).expect(rute);
            assert_eq!(r.status, 200, "{rute} saat darurat: {}", r.body_json);
        }
        // uia/ringkas saat darurat: boleh 400 jujur di non-Windows,
        // tidak boleh 423.
        let uia = j2
            .tangani_rute_post_json("/v099/uia/ringkas", "{}", true)
            .expect("uia");
        assert_ne!(uia.status, 423, "{}", uia.body_json);
        // Status jujur: vision/playback/eksekusi rutinitas belum
        // terhubung, barge-in baru diminta bukan diaktifkan.
        let st2 = j2
            .tangani_rute_post_json("/v099/status", "{}", false)
            .expect("status");
        for penanda in [
            r#""vision_terhubung":false"#,
            r#""playback_terhubung":false"#,
            r#""rutinitas_dieksekusi":false"#,
            r#""barge_in_diminta":"#,
        ] {
            assert!(
                st2.body_json.contains(penanda),
                "{penanda}: {}",
                st2.body_json
            );
        }
        assert!(!st2.body_json.contains("barge_in_diaktifkan"));

        // Sinyal berhenti basi dibersihkan saat pemutaran mulai.
        j.sinyal_berhenti_putar.store(true, Ordering::SeqCst);
        j.sinyal_darurat_putar.store(true, Ordering::SeqCst);
        let _ = j.putar_audio_robot_keras(&[100i16; 160], 16_000);
        assert!(!j.sinyal_berhenti_putar.load(Ordering::SeqCst));
        assert!(!j.sinyal_darurat_putar.load(Ordering::SeqCst));

        // Ringkasan bicara robot: rahasia tidak ikut terbaca.
        let ringkas = j
            .tangani_rute_post_json(
                "/v099/suara/ringkas",
                r#"{"teks":"Selesai. OTP:123456 password=hunter2"}"#,
                false,
            )
            .expect("ringkas");
        assert_eq!(ringkas.status, 200);
        assert!(
            !ringkas.body_json.contains("123456"),
            "{}",
            ringkas.body_json
        );
        assert!(
            !ringkas.body_json.contains("hunter2"),
            "{}",
            ringkas.body_json
        );

        // suap_blok: sample rate tidak sah galat; blok sah tidak membuang sisa.
        assert!(j.suap_blok_ke_pipeline(&[0i16; 320], 100).is_err());
        assert!(j.suap_blok_ke_pipeline(&[0i16; 320], 16_000).is_ok());
    }
}
