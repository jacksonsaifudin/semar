//! Sidecar llama-server otomatis (llama.cpp).
//!
//! Bila di sebelah semar(.exe) ada folder `runtime/` berisi
//! `llama-server(.exe)` dan satu berkas model `.gguf` (di
//! `runtime/` atau `runtime/models/`), SEMAR menyalakannya
//! sendiri di 127.0.0.1 saat mulai dan mematikannya bersih
//! saat SEMAR tutup. Pengguna cukup ekstrak lalu klik dua
//! kali: tidak perlu instal Ollama/llama.cpp manual.
//!
//! Jujur soal batasnya:
//! - SEMAR tidak mengunduh apa pun. Runtime dan model harus
//!   sudah ada di folder `runtime/` (model .gguf biasanya
//!   1-4 GB, jadi tidak ikut paket SEMAR).
//! - Bila runtime/model tidak ada, SEMAR tetap jalan dengan
//!   otak lokalnya dan menyatakan apa adanya apa yang kurang.
//! - Bila port sudah dipakai server lain, SEMAR tidak
//!   menyalakan apa pun dan tidak membunuh proses orang lain.
//! - `SEMAR_NO_SIDECAR=1` mematikan fitur ini. Path bisa
//!   diarahkan lewat `SEMAR_LLAMA_SERVER`, `SEMAR_MODEL_GGUF`,
//!   dan `SEMAR_LLAMA_PORT`.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Port bawaan sidecar. Bukan 8080 (sering dipakai aplikasi
/// lain) dan bukan 11434 (Ollama Bos sendiri, jangan diganggu).
pub const PORT_BAWAAN: u16 = 18080;

/// Hasil deteksi folder runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deteksi {
    /// Runtime + model ketemu, siap dinyalakan.
    Siap { program: PathBuf, model: PathBuf },
    /// Salah satu/semuanya tidak ada; `pesan` jujur untuk Bos.
    TidakAda { pesan: String },
    /// Dimatikan lewat SEMAR_NO_SIDECAR.
    Dimatikan,
}

/// Nama berkas program menurut platform.
fn nama_program() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// Folder tempat semar(.exe) berada.
pub fn folder_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn berkas_ada(path: &Path) -> bool {
    path.is_file()
}

/// Cari satu .gguf di folder (urutan nama, deterministik).
/// Bila banyak, yang pertama menurut nama; Bos bisa memilih
/// persis lewat SEMAR_MODEL_GGUF.
fn cari_gguf(folder: &Path) -> Option<PathBuf> {
    let mut kandidat: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("gguf"))
        })
        .collect();
    kandidat.sort();
    kandidat.into_iter().next()
}

/// Deteksi sidecar dari folder dasar (folder exe) + env.
/// `env` disuntik supaya bisa dites tanpa mengubah env proses.
pub fn deteksi_dari(dasar: &Path, env: &dyn Fn(&str) -> Option<String>) -> Deteksi {
    if env("SEMAR_NO_SIDECAR").is_some_and(|v| v.trim() == "1") {
        return Deteksi::Dimatikan;
    }
    let runtime = dasar.join("runtime");
    let program = match env("SEMAR_LLAMA_SERVER").filter(|v| !v.trim().is_empty()) {
        Some(p) => PathBuf::from(p.trim()),
        None => runtime.join(nama_program()),
    };
    let model = match env("SEMAR_MODEL_GGUF").filter(|v| !v.trim().is_empty()) {
        Some(p) => Some(PathBuf::from(p.trim())),
        None => cari_gguf(&runtime).or_else(|| cari_gguf(&runtime.join("models"))),
    };
    match (berkas_ada(&program), model) {
        (true, Some(model)) if berkas_ada(&model) => Deteksi::Siap { program, model },
        (false, _) => Deteksi::TidakAda {
            pesan: format!(
                "Model lokal sidecar tidak dinyalakan: {} belum ada. Taruh llama-server dan berkas model .gguf di folder runtime sebelah SEMAR bila mau model lokal tanpa instal apa pun; otak lokal SEMAR tetap bekerja.",
                program.display()
            ),
        },
        (true, _) => Deteksi::TidakAda {
            pesan: format!(
                "Model lokal sidecar tidak dinyalakan: llama-server ada, tetapi berkas model .gguf belum ada di {} (atau subfolder models). SEMAR tidak mengunduh model; taruh berkas .gguf-nya di sana. Otak lokal SEMAR tetap bekerja.",
                runtime.display()
            ),
        },
    }
}

/// Port dari env SEMAR_LLAMA_PORT, else bawaan. Nilai rusak
/// jatuh ke bawaan (bukan gagal total).
pub fn port_dari_env(env: &dyn Fn(&str) -> Option<String>) -> u16 {
    env("SEMAR_LLAMA_PORT")
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p >= 1024)
        .unwrap_or(PORT_BAWAAN)
}

/// Nama model untuk konfigurasi otak: nama berkas tanpa
/// .gguf, dibersihkan ke karakter yang diterima konfigurasi.
/// llama-server sendiri melayani model yang dimuat apa pun
/// nama yang diminta klien, jadi nama ini label jujur saja.
pub fn nama_model(model: &Path) -> String {
    let stem = model
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model-lokal");
    let bersih: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':') {
                c
            } else {
                '-'
            }
        })
        .take(128)
        .collect();
    if bersih.trim_matches('-').is_empty() {
        "model-lokal".to_string()
    } else {
        bersih
    }
}

/// True bila ada yang mendengarkan di 127.0.0.1:port.
pub fn port_terpakai(port: u16) -> bool {
    TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(300),
    )
    .is_ok()
}

/// Cek /health llama-server: 200 = model termuat dan siap,
/// 503 = masih memuat model. None = belum menjawab.
pub fn sehat(port: u16) -> Option<bool> {
    let mut stream = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(500),
    )
    .ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .ok()?;
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf).ok()?;
    let teks = String::from_utf8_lossy(&buf[..n]);
    if teks.contains(" 200") {
        Some(true)
    } else if teks.contains(" 503") {
        Some(false)
    } else {
        None
    }
}

/// Sidecar yang sedang hidup. Drop mematikan prosesnya:
/// SEMAR tutup (termasuk Ctrl+C yang rapi) = llama-server
/// ikut berhenti, tidak ada proses yatim memakan RAM.
pub struct Sidecar {
    anak: Option<Child>,
    pub port: u16,
    pub model: PathBuf,
}

impl Sidecar {
    /// Base URL kompatibel OpenAI untuk konfigurasi otak.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    /// Tunggu sampai /health 200 atau batas waktu habis.
    /// Model besar di CPU bisa memuat semenit lebih; pemanggil
    /// memilih batasnya dan menyatakan hasilnya apa adanya.
    /// Mengembalikan true bila siap; false bila anak mati
    /// duluan atau batas habis (proses tetap hidup supaya
    /// bisa siap belakangan, kecuali sudah mati).
    pub fn tunggu_siap(&mut self, batas: Duration) -> bool {
        let mulai = Instant::now();
        loop {
            if sehat(self.port) == Some(true) {
                return true;
            }
            if let Some(anak) = self.anak.as_mut() {
                if matches!(anak.try_wait(), Ok(Some(_))) {
                    return false;
                }
            }
            if mulai.elapsed() >= batas {
                return false;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// Matikan bersih: minta berhenti, tunggu sebentar, paksa
    /// bila membandel. Aman dipanggil berkali-kali.
    pub fn matikan(&mut self) {
        if let Some(mut anak) = self.anak.take() {
            let _ = anak.kill();
            let _ = anak.wait();
        }
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.matikan();
    }
}

/// Nyalakan sidecar hasil deteksi. Err = pesan jujur untuk
/// Bos; SEMAR tetap jalan tanpa sidecar.
pub fn nyalakan(program: &Path, model: &Path, port: u16) -> Result<Sidecar, String> {
    if port_terpakai(port) {
        return Err(format!(
            "Model lokal sidecar tidak dinyalakan: port 127.0.0.1:{port} sudah dipakai proses lain. SEMAR tidak mengganggu proses itu. Ganti port lewat SEMAR_LLAMA_PORT bila mau, Bos."
        ));
    }
    // Log di folder runtime bila bisa ditulis; kalau tidak,
    // buang keluaran (panel tetap jalan, galat spawn tetap
    // dilaporkan dari hasil Command).
    let log = program
        .parent()
        .map(|d| d.join("llama-server.log"))
        .and_then(|p| std::fs::File::create(p).ok());
    let (out, err): (Stdio, Stdio) = match log {
        Some(f) => match f.try_clone() {
            Ok(g) => (Stdio::from(f), Stdio::from(g)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        None => (Stdio::null(), Stdio::null()),
    };
    let mut perintah = Command::new(program);
    perintah
        .arg("-m")
        .arg(model)
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .arg("-c")
        .arg("4096")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: jangan munculkan jendela konsol
        // hitam saat Bos klik dua kali semar.exe.
        perintah.creation_flags(0x0800_0000);
    }
    let anak = perintah.spawn().map_err(|e| {
        format!(
            "Model lokal sidecar gagal dinyalakan ({}): {e}. Periksa berkas llama-server di folder runtime; otak lokal SEMAR tetap bekerja.",
            program.display()
        )
    })?;
    Ok(Sidecar {
        anak: Some(anak),
        port,
        model: model.to_path_buf(),
    })
}

/// Satu pintu untuk cmd_serve: deteksi + nyalakan + pesan
/// jujur. Mengembalikan sidecar hidup (pegang sampai SEMAR
/// tutup) atau None beserta pesan untuk dicetak.
pub fn mulai_otomatis() -> (Option<Sidecar>, String) {
    let env = |k: &str| std::env::var(k).ok();
    match deteksi_dari(&folder_exe(), &env) {
        Deteksi::Dimatikan => (
            None,
            "Model lokal sidecar dimatikan (SEMAR_NO_SIDECAR=1).".to_string(),
        ),
        Deteksi::TidakAda { pesan } => (None, pesan),
        Deteksi::Siap { program, model } => {
            let port = port_dari_env(&env);
            match nyalakan(&program, &model, port) {
                Ok(mut sidecar) => {
                    let nama = nama_model(&model);
                    if sidecar.tunggu_siap(Duration::from_secs(30)) {
                        (
                            Some(sidecar),
                            format!(
                                "Model lokal sidecar siap: {nama} di 127.0.0.1:{port} (llama-server, tanpa mengirim apa pun keluar)."
                            ),
                        )
                    } else {
                        // Masih memuat atau mati: nyatakan apa
                        // adanya. Proses yang masih hidup tetap
                        // dipegang supaya bisa dipakai begitu
                        // siap dan tetap dimatikan saat tutup.
                        (
                            Some(sidecar),
                            format!(
                                "Model lokal sidecar {nama} dinyalakan di 127.0.0.1:{port} tetapi belum siap sesudah 30 detik (model besar di CPU memang lama memuat). SEMAR tetap jalan; coba lagi perintahnya sebentar lagi, Bos."
                            ),
                        )
                    }
                }
                Err(pesan) => (None, pesan),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_kosong(_: &str) -> Option<String> {
        None
    }

    fn folder_uji(nama: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("semar-sidecar-{nama}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("runtime")).unwrap();
        dir
    }

    #[test]
    fn tanpa_runtime_jujur_tidak_ada() {
        let dir = folder_uji("kosong");
        match deteksi_dari(&dir, &env_kosong) {
            Deteksi::TidakAda { pesan } => {
                assert!(pesan.contains("belum ada"), "{pesan}");
                assert!(pesan.contains("otak lokal"), "{pesan}");
            }
            lain => panic!("harusnya TidakAda: {lain:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_tanpa_model_jujur() {
        let dir = folder_uji("tanpa-model");
        std::fs::write(dir.join("runtime").join(nama_program()), b"x").unwrap();
        match deteksi_dari(&dir, &env_kosong) {
            Deteksi::TidakAda { pesan } => {
                assert!(pesan.contains(".gguf"), "{pesan}");
                assert!(pesan.contains("tidak mengunduh"), "{pesan}");
            }
            lain => panic!("harusnya TidakAda: {lain:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_dan_model_siap() {
        let dir = folder_uji("siap");
        std::fs::write(dir.join("runtime").join(nama_program()), b"x").unwrap();
        std::fs::create_dir_all(dir.join("runtime").join("models")).unwrap();
        std::fs::write(
            dir.join("runtime").join("models").join("Qwen2.5-3B.gguf"),
            b"GGUF",
        )
        .unwrap();
        match deteksi_dari(&dir, &env_kosong) {
            Deteksi::Siap { program, model } => {
                assert!(program.ends_with(nama_program()));
                assert!(model.ends_with("Qwen2.5-3B.gguf"));
            }
            lain => panic!("harusnya Siap: {lain:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dimatikan_lewat_env() {
        let dir = folder_uji("mati");
        let env = |k: &str| (k == "SEMAR_NO_SIDECAR").then(|| "1".to_string());
        assert_eq!(deteksi_dari(&dir, &env), Deteksi::Dimatikan);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn port_env_dan_bawaan() {
        assert_eq!(port_dari_env(&env_kosong), PORT_BAWAAN);
        let env = |k: &str| (k == "SEMAR_LLAMA_PORT").then(|| "19090".to_string());
        assert_eq!(port_dari_env(&env), 19090);
        let env_rusak = |k: &str| (k == "SEMAR_LLAMA_PORT").then(|| "abc".to_string());
        assert_eq!(port_dari_env(&env_rusak), PORT_BAWAAN);
        let env_rendah = |k: &str| (k == "SEMAR_LLAMA_PORT").then(|| "80".to_string());
        assert_eq!(port_dari_env(&env_rendah), PORT_BAWAAN);
    }

    #[test]
    fn nama_model_dibersihkan() {
        assert_eq!(
            nama_model(Path::new("runtime/Qwen2.5-3B-Instruct-Q4_K_M.gguf")),
            "Qwen2.5-3B-Instruct-Q4_K_M"
        );
        assert_eq!(
            nama_model(Path::new("model saya (1).gguf")),
            "model-saya--1-"
        );
    }

    #[test]
    fn port_terpakai_ditolak_tanpa_mengganggu() {
        // Dengarkan sendiri di port bebas, lalu nyalakan harus
        // menolak jujur, bukan membunuh pendengar.
        let pendengar = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = pendengar.local_addr().unwrap().port();
        assert!(port_terpakai(port));
        let hasil = nyalakan(
            Path::new("/tidak/ada/llama-server"),
            Path::new("m.gguf"),
            port,
        );
        match hasil {
            Err(pesan) => assert!(pesan.contains("sudah dipakai"), "{pesan}"),
            Ok(_) => panic!("harusnya menolak port terpakai"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn nyala_sehat_dan_mati_bersih() {
        // llama-server palsu: skrip shell yang melayani /health
        // 200 sekali pakai nc tidak tersedia di semua mesin;
        // pakai python3 bila ada, lewati jujur bila tidak ada.
        if Command::new("python3").arg("--version").output().is_err() {
            return;
        }
        let dir = folder_uji("hidup");
        let program = dir.join("runtime").join(nama_program());
        // Ambil port dari argumen --port seperti llama-server.
        std::fs::write(
            &program,
            "#!/usr/bin/env python3\nimport socket,sys\nport=int(sys.argv[sys.argv.index('--port')+1])\ns=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind(('127.0.0.1',port));s.listen(5)\nwhile True:\n c,_=s.accept();c.recv(4096);c.sendall(b'HTTP/1.0 200 OK\\r\\nContent-Length: 2\\r\\n\\r\\n{}');c.close()\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let model = dir.join("runtime").join("uji.gguf");
        std::fs::write(&model, b"GGUF").unwrap();
        // Port bebas: ikat lalu lepas.
        let port = {
            let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            l.local_addr().unwrap().port()
        };
        let mut sidecar = nyalakan(&program, &model, port).expect("sidecar palsu nyala");
        assert_eq!(sidecar.base_url(), format!("http://127.0.0.1:{port}/v1"));
        assert!(sidecar.tunggu_siap(Duration::from_secs(10)), "health 200");
        sidecar.matikan();
        // Sesudah mati port bebas lagi (beri napas OS).
        let mut bebas = false;
        for _ in 0..20 {
            if !port_terpakai(port) {
                bebas = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(bebas, "port harus bebas sesudah sidecar dimatikan");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
