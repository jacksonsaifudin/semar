//! Regresi lima temuan verifikasi keamanan :
//! WAV raksasa/perangkat khusus, backend MCP ambigu, simpan
//! fakta temporal, offset lowercase Unicode, baris stdin MCP
//! tanpa batas. Tes memakai API publik yang sudah ada supaya
//! kegagalannya terbukti di kode sebelum perbaikan.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementIdentity, ElementRole, ElementSnapshot, VolumeStatus};
use semar::engine::{Engine, Launcher, SystemLauncher};
use semar::sandbox::Sandbox;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-gemini-{tag}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_plain(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(SystemLauncher),
    )
    .unwrap()
}

// ----------------------------------------------------------------
// Temuan 1: transcribe_wav_file membaca seluruh berkas dulu
// ----------------------------------------------------------------

#[cfg(unix)]
#[test]
fn f1_perangkat_khusus_dan_folder_ditolak_sebagai_bukan_reguler() {
    for path in [Path::new("/dev/null"), Path::new("/dev/zero")] {
        let err = semar::voice_offline::transcribe_wav_file(path)
            .expect_err("perangkat khusus harus ditolak");
        assert!(err.contains("berkas reguler"), "{}: {err}", path.display());
    }
    let dir = temp_dir("f1-folder");
    let err = semar::voice_offline::transcribe_wav_file(&dir).expect_err("folder ditolak");
    assert!(err.contains("berkas reguler"), "{err}");
    // Symlink ke perangkat khusus ikut ditolak (target dinilai).
    let link = dir.join("tautan.wav");
    std::os::unix::fs::symlink("/dev/null", &link).unwrap();
    let err = semar::voice_offline::transcribe_wav_file(&link).expect_err("symlink perangkat");
    assert!(err.contains("berkas reguler"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f1_berkas_melewati_64mb_ditolak_dan_tepat_64mb_bukan_galat_ukuran() {
    let dir = temp_dir("f1-ukuran");
    let big = dir.join("besar.wav");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(file);
    let err = semar::voice_offline::transcribe_wav_file(&big).expect_err(">64MB ditolak");
    assert!(err.contains("64 MB"), "{err}");

    let exact = dir.join("tepat.wav");
    let file = std::fs::File::create(&exact).unwrap();
    file.set_len(64 * 1024 * 1024).unwrap();
    drop(file);
    let err = semar::voice_offline::transcribe_wav_file(&exact)
        .expect_err("nol 64MB bukan WAV sah, tetapi bukan galat ukuran");
    assert!(!err.contains("melewati batas"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn poc_fifo_tanpa_penulis_tidak_menggantung() {
    let dir = temp_dir("f1-fifo");
    let fifo = dir.join("pipa.wav");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let err = semar::voice_offline::transcribe_wav_file(&fifo)
        .expect_err("FIFO harus ditolak, bukan dibaca");
    assert!(err.contains("berkas reguler"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f1_wav_kecil_sah_tetap_tertranskrip() {
    let dir = temp_dir("f1-sah");
    let path = dir.join("kecil.wav");
    // WAV PCM16 mono 8000 Hz, 800 sampel hening.
    let data_len = 1600u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(wav.len() + data_len as usize, 0);
    std::fs::write(&path, wav).unwrap();
    assert!(semar::voice_offline::transcribe_wav_file(&path).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Temuan 2: backend MCP hanya cocok role+name
// ----------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    elements: Vec<ElementSnapshot>,
    script: Option<(usize, Vec<Vec<ElementSnapshot>>)>,
    activated: Vec<String>,
    typed: Vec<(String, String)>,
}

#[derive(Clone, Default)]
struct FakeDesktop {
    state: Arc<Mutex<FakeState>>,
}

impl FakeDesktop {
    fn with_elements(elements: Vec<ElementSnapshot>) -> Self {
        let fake = Self::default();
        fake.state.lock().unwrap().elements = elements;
        fake
    }
    fn arm_script(&self, generations: Vec<Vec<ElementSnapshot>>) {
        self.state.lock().unwrap().script = Some((0, generations));
    }
    fn activated(&self) -> Vec<String> {
        self.state.lock().unwrap().activated.clone()
    }
    fn typed(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().typed.clone()
    }
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        let mut state = self.state.lock().unwrap();
        if let Some((count, generations)) = &mut state.script {
            let index = (*count).min(generations.len() - 1);
            *count += 1;
            return Ok(generations[index].clone());
        }
        Ok(state.elements.clone())
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .activated
            .push(identity.element_id.clone());
        Ok(())
    }
    fn type_in_element(&self, identity: &ElementIdentity, text: &str) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .typed
            .push((identity.element_id.clone(), text.to_string()));
        Ok(())
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Ok(VolumeStatus {
            percent: 50,
            muted: false,
        })
    }
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn el(
    id: &str,
    app: &str,
    role: ElementRole,
    name: &str,
    bounds: Option<Bounds>,
) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap-uji".to_string(),
        element_id: id.to_string(),
        app: app.to_string(),
        window_id: "w1".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds,
        actions: vec!["activate".to_string()],
        value: None,
    }
}

fn engine_fake(fake: &FakeDesktop) -> (Engine, PathBuf) {
    let dir = temp_dir("f2");
    let engine = Engine::with_desktop(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
        Box::new(fake.clone()),
    )
    .unwrap();
    (engine, dir)
}

fn rpc(engine: &Engine, line: &str) -> String {
    engine.mcp_rpc(line).expect("balasan RPC")
}

fn lease_and_snapshot(engine: &Engine) -> u64 {
    let reply = rpc(
        engine,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_lease","arguments":{"action":"acquire","holder":"uji","ttl_ms":30000}}}"#,
    );
    let token = reply
        .split("\"lease_token\":")
        .nth(1)
        .and_then(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .unwrap_or_else(|| panic!("lease_token tidak ada: {reply}"));
    let reply = rpc(
        engine,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
    );
    assert!(!reply.contains("\"isError\":true"), "snapshot: {reply}");
    token
}

fn click_ref(engine: &Engine, token: u64, reference: usize) -> String {
    rpc(
        engine,
        &format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":{reference},"lease_token":{token}}}}}}}"#
        ),
    )
}

#[test]
fn f2_klik_duplikat_beda_bounds_mengenai_yang_dipilih() {
    let fake = FakeDesktop::with_elements(vec![
        el(
            "kiri",
            "editor",
            ElementRole::Button,
            "Simpan",
            Bounds::new(10, 10, 80, 32),
        ),
        el(
            "kanan",
            "editor",
            ElementRole::Button,
            "Simpan",
            Bounds::new(300, 10, 80, 32),
        ),
    ]);
    let (engine, dir) = engine_fake(&fake);
    let token = lease_and_snapshot(&engine);
    let reply = click_ref(&engine, token, 2);
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    assert_eq!(fake.activated(), vec!["kanan".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_klik_duplikat_beda_aplikasi_mengenai_aplikasi_yang_dipilih() {
    let fake = FakeDesktop::with_elements(vec![
        el(
            "app-a",
            "editor",
            ElementRole::Button,
            "Simpan",
            Bounds::new(10, 10, 80, 32),
        ),
        el(
            "app-b",
            "peramban",
            ElementRole::Button,
            "Simpan",
            Bounds::new(10, 10, 80, 32),
        ),
    ]);
    let (engine, dir) = engine_fake(&fake);
    let token = lease_and_snapshot(&engine);
    let reply = click_ref(&engine, token, 2);
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    assert_eq!(fake.activated(), vec!["app-b".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_kembar_persis_ambigu_tidak_mengeksekusi_pertama() {
    let fake = FakeDesktop::with_elements(vec![
        el(
            "satu",
            "editor",
            ElementRole::Button,
            "Simpan",
            Bounds::new(10, 10, 80, 32),
        ),
        el(
            "dua",
            "editor",
            ElementRole::Button,
            "Simpan",
            Bounds::new(10, 10, 80, 32),
        ),
    ]);
    let (engine, dir) = engine_fake(&fake);
    let token = lease_and_snapshot(&engine);
    let reply = click_ref(&engine, token, 1);
    assert!(reply.contains("\"isError\":true"), "{reply}");
    assert!(reply.contains("ambigu"), "{reply}");
    assert!(fake.activated().is_empty(), "{:?}", fake.activated());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_ketik_duplikat_beda_bounds_mengenai_kolom_yang_dipilih() {
    let fake = FakeDesktop::with_elements(vec![
        el(
            "kolom-a",
            "editor",
            ElementRole::TextField,
            "Nama",
            Bounds::new(10, 10, 200, 28),
        ),
        el(
            "kolom-b",
            "editor",
            ElementRole::TextField,
            "Nama",
            Bounds::new(10, 60, 200, 28),
        ),
    ]);
    let (engine, dir) = engine_fake(&fake);
    let token = lease_and_snapshot(&engine);
    let reply = rpc(
        &engine,
        &format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_type","arguments":{{"ref":2,"text":"halo","lease_token":{token}}}}}}}"#
        ),
    );
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    assert_eq!(
        fake.typed(),
        vec![("kolom-b".to_string(), "halo".to_string())]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_elemen_berpindah_sesudah_verifikasi_tidak_diklik() {
    let awal = vec![el(
        "target",
        "editor",
        ElementRole::Button,
        "Simpan",
        Bounds::new(10, 10, 80, 32),
    )];
    let pindah = vec![el(
        "target",
        "editor",
        ElementRole::Button,
        "Simpan",
        Bounds::new(11, 10, 80, 32),
    )];
    let fake = FakeDesktop::with_elements(awal.clone());
    let (engine, dir) = engine_fake(&fake);
    // Snapshot + verifikasi segar melihat posisi awal; pembacaan
    // backend tepat sebelum aksi melihat elemen sudah berpindah.
    fake.arm_script(vec![awal.clone(), awal, pindah]);
    let token = lease_and_snapshot(&engine);
    let reply = click_ref(&engine, token, 1);
    assert!(reply.contains("\"isError\":true"), "{reply}");
    assert!(fake.activated().is_empty(), "{:?}", fake.activated());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_tanpa_bounds_tidak_cocok_dengan_bounds_nol() {
    let awal = vec![el("target", "editor", ElementRole::Button, "Simpan", None)];
    let berubah = vec![el(
        "target",
        "editor",
        ElementRole::Button,
        "Simpan",
        Some(Bounds {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }),
    )];
    let fake = FakeDesktop::with_elements(awal.clone());
    let (engine, dir) = engine_fake(&fake);
    fake.arm_script(vec![awal.clone(), awal, berubah]);
    let token = lease_and_snapshot(&engine);
    let reply = click_ref(&engine, token, 1);
    assert!(reply.contains("\"isError\":true"), "{reply}");
    assert!(fake.activated().is_empty(), "{:?}", fake.activated());
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Temuan 3: save_temporal menulis langsung
// ----------------------------------------------------------------

#[test]
fn f3_rahasia_diredaksi_sebelum_simpan_dan_format_tetap_sah() {
    let dir = temp_dir("f3-redaksi");
    let engine = engine_plain(&dir);
    let out = engine.handle_command("ingat fakta saya kota jakarta");
    assert!(out.message.contains("jakarta"), "{}", out.message);
    let out = engine.handle_command("ingat fakta saya sandi password=uji-1");
    assert!(!out.failed, "{}", out.message);
    let isi = std::fs::read_to_string(dir.join(".semar-fakta-temporal.txt")).unwrap();
    assert!(!isi.contains("uji-1"), "rahasia ikut tersimpan: {isi}");
    assert!(isi.contains("[direduksi]"), "{isi}");
    assert!(isi.contains("jakarta"), "fakta biasa hilang: {isi}");
    // Checksum/format tetap sah sesudah redaksi.
    let mem = semar::memory_temporal::TemporalMemory::deserialize(&isi).unwrap();
    assert!(mem.fact_count() >= 2);
    // Tidak ada sisa berkas sementara.
    let sisa: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(sisa.is_empty(), "sisa temp: {sisa:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn f3_symlink_target_ditolak_dan_izin_0600() {
    use std::os::unix::fs::PermissionsExt;
    // Target symlink: berkas korban di luar sandbox tidak ditimpa.
    let dir = temp_dir("f3-symlink");
    let korban = dir.join("korban.txt");
    std::fs::write(&korban, "isi korban utuh").unwrap();
    let sandbox_dir = dir.join("sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    std::os::unix::fs::symlink(&korban, sandbox_dir.join(".semar-fakta-temporal.txt")).unwrap();
    let engine = engine_plain(&sandbox_dir);
    let out = engine.handle_command("ingat fakta saya kota jakarta");
    assert!(out.failed, "symlink harus gagal jujur: {}", out.message);
    assert_eq!(
        std::fs::read_to_string(&korban).unwrap(),
        "isi korban utuh",
        "symlink diikuti dan korban ditimpa"
    );
    drop(engine);

    // Berkas lama 0644 diganti atomik menjadi 0600.
    let dir2 = temp_dir("f3-izin");
    let target = dir2.join(".semar-fakta-temporal.txt");
    std::fs::write(&target, "lama").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
    let engine = engine_plain(&dir2);
    let out = engine.handle_command("ingat fakta saya kota jakarta");
    assert!(!out.failed, "{}", out.message);
    let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "izin berkas fakta {mode:o}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

// ----------------------------------------------------------------
// Temuan 4: arg_after offset lowercase Unicode
// ----------------------------------------------------------------

#[test]
fn f4_kelvin_sign_pada_awalan_perintah_hasilnya_benar() {
    let dir = temp_dir("f4-kelvin");
    let engine = engine_plain(&dir);
    // U+212A KELVIN SIGN lowercase menjadi 'k' ASCII.
    let out = engine.handle_command("\u{212a}lik dom 3");
    assert!(
        out.message.contains("browser belum tersambung"),
        "argumen sesudah Kelvin salah potong: {}",
        out.message
    );
    let out = engine.handle_command("\u{212a}etik dom 2 halo");
    assert!(
        out.message.contains("browser belum tersambung"),
        "argumen sesudah Kelvin salah potong: {}",
        out.message
    );
    // Kapital ASCII biasa tetap jalan.
    let out = engine.handle_command("KLIK DOM 3");
    assert!(
        out.message.contains("browser belum tersambung"),
        "{}",
        out.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f4_unicode_lain_tidak_panik_dan_argumen_utuh() {
    let dir = temp_dir("f4-unicode");
    let engine = engine_plain(&dir);
    let out = engine.handle_command("ingat fakta saya kota \u{212a}ota-baru");
    assert!(!out.failed, "{}", out.message);
    let out = engine.handle_command("cari fakta \u{212a}ota");
    assert!(out.message.contains("kota"), "{}", out.message);
    // U+0130 lowercase mengembang jadi dua scalar: tidak cocok
    // awalan 'ingat', tidak boleh panik atau salah potong.
    let out = engine.handle_command("\u{130}ngat fakta saya kota bandung");
    assert!(
        !out.message.contains("Fakta tercatat"),
        "İ tidak boleh dianggap 'i' polos: {}",
        out.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Temuan 5: cmd_mcp membaca baris stdin tanpa batas
// ----------------------------------------------------------------

#[test]
fn f5_baris_raksasa_ditolak_sebelum_newline_dan_baris_berikutnya_jalan() {
    let dir = temp_dir("f5-mcp");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["mcp", "--sandbox"])
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        let mut lines = BufReader::new(stdout).lines();
        while let Some(Ok(line)) = lines.next() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    // 1 MiB + 64 KiB tanpa newline: penolakan harus datang
    // sebelum baris selesai, bukan sesudah seluruh baris ditelan.
    let raksasa = vec![b'a'; semar::mcp_transport::MAX_MESSAGE_BYTES + 65_536];
    stdin.write_all(&raksasa).unwrap();
    stdin.flush().unwrap();
    let reply = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("baris raksasa harus ditolak sebelum newline tiba");
    assert!(reply.contains("batas"), "penolakan jujur: {reply}");
    // Sisa baris raksasa dibuang; baris sah berikutnya diproses.
    stdin.write_all(b"sisa-raksasa\n").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n")
        .unwrap();
    stdin.flush().unwrap();
    let reply = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("ping sesudah baris raksasa harus dibalas");
    assert!(reply.contains("\"id\":7"), "{reply}");
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success(), "status keluar {status}");
    let _ = reader.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f5_utf8_rusak_ditolak_per_baris_bukan_mematikan_proses() {
    let dir = temp_dir("f5-utf8");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["mcp", "--sandbox"])
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"\xff\xfe bukan utf8\n").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}\n")
        .unwrap();
    drop(stdin);
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "status {status}, keluaran: {out}");
    assert!(out.contains("\"id\":9"), "ping tetap dibalas: {out}");
    assert_eq!(out.lines().count(), 2, "satu galat + satu ping: {out}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Varian adversarial tambahan
// ----------------------------------------------------------------

#[cfg(unix)]
#[test]
fn f1_symlink_ke_berkas_reguler_tetap_boleh() {
    let dir = temp_dir("f1-symlink-sah");
    let asli = dir.join("asli.wav");
    std::fs::write(&asli, b"bukan wav").unwrap();
    let link = dir.join("tautan.wav");
    std::os::unix::fs::symlink(&asli, &link).unwrap();
    let err = semar::voice_offline::transcribe_wav_file(&link)
        .expect_err("isi bukan WAV, tetapi berkas reguler");
    assert!(!err.contains("berkas reguler"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_ketik_kembar_persis_ambigu_tidak_mengetik() {
    let fake = FakeDesktop::with_elements(vec![
        el(
            "satu",
            "editor",
            ElementRole::TextField,
            "Nama",
            Bounds::new(10, 10, 200, 28),
        ),
        el(
            "dua",
            "editor",
            ElementRole::TextField,
            "Nama",
            Bounds::new(10, 10, 200, 28),
        ),
    ]);
    let (engine, dir) = engine_fake(&fake);
    let token = lease_and_snapshot(&engine);
    let reply = rpc(
        &engine,
        &format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_type","arguments":{{"ref":1,"text":"halo","lease_token":{token}}}}}}}"#
        ),
    );
    assert!(reply.contains("\"isError\":true"), "{reply}");
    assert!(reply.contains("ambigu"), "{reply}");
    assert!(fake.typed().is_empty(), "{:?}", fake.typed());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn f3_hardlink_dan_rahasia_di_subjek_ditolak_teredaksi() {
    let dir = temp_dir("f3-hardlink");
    let korban = dir.join("korban.txt");
    std::fs::write(&korban, "isi korban utuh").unwrap();
    let sandbox_dir = dir.join("sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    std::fs::hard_link(&korban, sandbox_dir.join(".semar-fakta-temporal.txt")).unwrap();
    let engine = engine_plain(&sandbox_dir);
    let out = engine.handle_command("ingat fakta saya kota jakarta");
    assert!(out.failed, "hardlink harus gagal jujur: {}", out.message);
    assert_eq!(std::fs::read_to_string(&korban).unwrap(), "isi korban utuh");
    drop(engine);

    let dir2 = temp_dir("f3-subjek");
    let engine = engine_plain(&dir2);
    let out = engine.handle_command("ingat fakta password=uji-2 kota jakarta");
    assert!(!out.failed, "{}", out.message);
    let isi = std::fs::read_to_string(dir2.join(".semar-fakta-temporal.txt")).unwrap();
    assert!(!isi.contains("uji-2"), "{isi}");
    assert!(semar::memory_temporal::TemporalMemory::deserialize(&isi).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn f4_kelvin_kapital_campuran_dan_argumen_kelvin_utuh() {
    let dir = temp_dir("f4-campuran");
    let engine = engine_plain(&dir);
    let out = engine.handle_command("\u{212a}LIK DOM 3");
    assert!(
        out.message.contains("browser belum tersambung"),
        "{}",
        out.message
    );
    let out = engine.handle_command("ingat fakta suhu satuan \u{212a}elvin");
    assert!(!out.failed, "{}", out.message);
    let out = engine.handle_command("fakta suhu satuan");
    assert!(out.message.contains("\u{212a}elvin"), "{}", out.message);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f5_batas_persis_crlf_dan_lewat_satu_byte() {
    let dir = temp_dir("f5-batas");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["mcp", "--sandbox"])
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // Ping sah yang di-padding spasi sampai tepat batas, CRLF.
    let ping = "{\"jsonrpc\":\"2.0\",\"id\":11,\"method\":\"ping\"}";
    let mut exact = ping.as_bytes().to_vec();
    exact.resize(semar::mcp_transport::MAX_MESSAGE_BYTES, b' ');
    stdin.write_all(&exact).unwrap();
    stdin.write_all(b"\r\n").unwrap();
    // Satu byte melewati batas dalam satu baris utuh.
    let mut over = ping.as_bytes().to_vec();
    over.resize(semar::mcp_transport::MAX_MESSAGE_BYTES + 1, b' ');
    stdin.write_all(&over).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":12,\"method\":\"ping\"}\n")
        .unwrap();
    drop(stdin);
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "status {status}: {out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert!(lines[0].contains("\"id\":11"), "tepat batas: {}", lines[0]);
    assert!(lines[1].contains("batas"), "lewat batas: {}", lines[1]);
    assert!(lines[2].contains("\"id\":12"), "berikutnya: {}", lines[2]);
    let _ = std::fs::remove_dir_all(&dir);
}
