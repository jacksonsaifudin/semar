//! CLI SEMAR.
//!
//! - `semar serve --sandbox DIR [--allow-app nama=/path/absolut]...`
//! - `semar demo` — bukti ujung-ke-ujung di proses yang sama
//! - `semar check [--allow-app nama=/path/absolut]... <perintah...>`
//! - `semar stop|reset --port N --token-file BERKAS` — kendali HUD

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, Classification};
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher, SystemLauncher};
use semar::mandor::{execute_plan, preview_display, preview_plan, HttpPlanner, MandorConfig};
use semar::sandbox::Sandbox;
use semar::server::Server;
use semar::voice::{speak_system, system_tts_backend, CommandSource};

fn print_help() {
    println!(
        "SEMAR — asisten kontrol komputer, izin hanya untuk aksi berisiko.\n\
         \n\
         Pakai:\n\
         \x20 semar serve --sandbox DIR [--allow-app nama=/path/absolut]...\n\
         \x20       [--mandor-url http://127.0.0.1:PORT/plan] [--mandor-token-file BERKAS]\n\
         \x20 semar mandor --sandbox DIR --mandor-url http://127.0.0.1:PORT/plan\n\
         \x20       [--allow-app nama=/path/absolut]... <tujuan...>\n\
         \x20 semar demo\n\
         \x20 semar check [--allow-app nama=/path/absolut]... <perintah...>\n\
         \x20 semar say <teks...>              (SEMAR membacakan teks)\n\
         \x20 semar voice-check                (cek kesiapan suara)\n\
         \x20 semar tray                       (menu + keadaan tray)\n\
         \x20 semar stop --port N --token-file BERKAS\n\
         \x20 semar reset --port N --token-file BERKAS\n\
         \n\
         Perintah teks (Indonesia/Inggris):\n\
         \x20 status | berhenti/stop | reset\n\
         \x20 notifikasi/notify <teks>\n\
         \x20 daftar/list file\n\
         \x20 baca/read <path-di-sandbox>\n\
         \x20 buat/create file <path> <isi...>   (berisiko: wajib persetujuan)\n\
         \x20 buka/open <aplikasi-daftar-izin>   (sepele)\n\
         \x20 buka/open https://...              (berisiko: wajib persetujuan)\n\
         \x20 ketik/type <teks> | tekan/press <tombol> | klik/click [x y]\n\
         \x20 kursor <x> <y> | gulir/scroll atas|bawah | fokus/focus <aplikasi>\n\
         \x20 tutup/close <aplikasi> | volume naik|turun|bisu|status | pengaturan [halaman]\n\
         \x20 daftar jendela | jendela aktif | daftar elemen   (sepele: baca keadaan)\n\
         \x20 aktifkan tombol <nama> | ketik di kolom <nama> <teks>  (berisiko)\n\
         \x20 tangkap layar <path.png>   (berisiko, sandbox saja)\n\
         \n\
         Suara: buka HUD lalu klik \"Bicara ke SEMAR\" (Chrome/Edge,\n\
         Bahasa Indonesia). SEMAR menjawab bersuara; suara Bos mutlak,\n\
         aksi berisiko yang diucapkan langsung dijalankan.\n\
         Izin hanya untuk aksi berisiko. Shell bebas, hapus, kata sandi,\n\
         uang, dan URL lokal/privat selalu ditolak."
    );
}

fn parse_allow_app(spec: &str, apps: &mut BTreeMap<String, AllowApp>) -> Result<(), String> {
    let (name, path) = spec
        .split_once('=')
        .ok_or_else(|| format!("--allow-app harus berbentuk nama=/path/absolut: {spec}"))?;
    let name = name.to_ascii_lowercase();
    if apps.contains_key(&name) {
        return Err(format!("--allow-app '{name}' dobel"));
    }
    if path.starts_with("--") {
        return Err(format!("--allow-app '{name}' path tidak valid: {path}"));
    }
    let app = AllowApp {
        path: PathBuf::from(path),
        args: Vec::new(),
    };
    // Jalur validasi yang sama untuk serve dan check.
    validate_allow_app(&name, &app)?;
    // Di CLI, aplikasi izin wajib benar-benar ada: check tidak boleh
    // bilang SEPELE untuk path yang tidak ada.
    let meta = std::fs::metadata(&app.path).map_err(|_| {
        format!(
            "aplikasi '{name}' tidak ditemukan di {}",
            app.path.display()
        )
    })?;
    if !meta.is_file() {
        return Err(format!("aplikasi '{name}' bukan berkas biasa"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(format!("aplikasi '{name}' tidak bisa dieksekusi"));
        }
    }
    apps.insert(name, app);
    Ok(())
}

fn read_mandor_token(path: &str) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("tidak bisa membaca token Mandor: {e}"))?;
    let mut content = String::new();
    Read::by_ref(&mut file)
        .take(4096)
        .read_to_string(&mut content)
        .map_err(|e| format!("tidak bisa membaca token Mandor: {e}"))?;
    Ok(content.trim().to_string())
}

fn mandor_config(
    url: &Option<String>,
    token_file: &Option<String>,
) -> Result<Option<MandorConfig>, String> {
    match (url, token_file) {
        (None, Some(_)) => Err("--mandor-token-file butuh --mandor-url".to_string()),
        (None, None) => Ok(None),
        (Some(url), token_file) => {
            let token = match token_file {
                Some(path) => Some(read_mandor_token(path)?),
                None => std::env::var("SEMAR_MANDOR_TOKEN").ok(),
            };
            Ok(Some(MandorConfig::parse(url, token)?))
        }
    }
}

fn cmd_serve(args: &[String]) -> Result<(), String> {
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut mandor_url: Option<String> = None;
    let mut mandor_token_file: Option<String> = None;
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sandbox" => {
                if sandbox_dir.is_some() {
                    return Err("--sandbox dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--sandbox butuh folder")?;
                if value.starts_with("--") {
                    return Err(format!("--sandbox butuh folder, bukan flag: {value}"));
                }
                sandbox_dir = Some(PathBuf::from(value));
            }
            "--allow-app" => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--mandor-url" => {
                if mandor_url.is_some() {
                    return Err("--mandor-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--mandor-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--mandor-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--mandor-token-file" => {
                if mandor_token_file.is_some() {
                    return Err("--mandor-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--mandor-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--mandor-token-file butuh path, bukan flag: {value}"
                    ));
                }
                mandor_token_file = Some(value.clone());
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        i += 1;
    }
    let sandbox_dir = sandbox_dir.ok_or("serve wajib --sandbox DIR")?;
    let mandor = mandor_config(&mandor_url, &mandor_token_file)?;
    let sandbox = Sandbox::open(&sandbox_dir)?;
    let app_names: Vec<String> = apps.keys().cloned().collect();
    let engine = Arc::new(Engine::new(sandbox, apps, Box::new(SystemLauncher))?);
    let server = Server::bind_with_mandor(engine, mandor)
        .map_err(|e| format!("tidak bisa bind HUD: {e}"))?;
    println!("SEMAR berjalan. Sandbox: {}", sandbox_dir.display());
    println!(
        "Aplikasi izin: {}",
        if app_names.is_empty() {
            "(tidak ada)".to_string()
        } else {
            app_names.join(", ")
        }
    );
    match server.mandor_label() {
        Some(label) => println!("Mandor terpasang: bridge {label}"),
        None => println!("Mandor belum dipasang (tambah --mandor-url untuk otak multi-langkah)."),
    }
    println!("Buka HUD ini di browser (token sesi ada di tautan):");
    println!("  {}", server.hud_url());
    println!("Tekan Ctrl+C untuk berhenti.");
    server.serve_forever();
    Ok(())
}

/// Pencatat untuk demo: membuktikan aplikasi/URL dibuka tanpa
/// benar-benar meluncurkan apa pun di mesin ini.
#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: std::sync::Arc<Mutex<Vec<String>>>,
}

fn recording_calls(launcher: &RecordingLauncher) -> Vec<String> {
    launcher
        .calls
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("url {url}"));
        Ok(())
    }
}

/// Tujuan bahasa bebas -> rencana Mandor -> pratinjau -> Bos yang
/// memutuskan menjalankan dan menyetujui tiap langkah berisiko.
fn cmd_mandor(args: &[String]) -> Result<(), String> {
    let mut sandbox_dir: Option<PathBuf> = None;
    let mut mandor_url: Option<String> = None;
    let mut mandor_token_file: Option<String> = None;
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sandbox" if words.is_empty() => {
                if sandbox_dir.is_some() {
                    return Err("--sandbox dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--sandbox butuh folder")?;
                if value.starts_with("--") {
                    return Err(format!("--sandbox butuh folder, bukan flag: {value}"));
                }
                sandbox_dir = Some(PathBuf::from(value));
            }
            "--allow-app" if words.is_empty() => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--mandor-url" if words.is_empty() => {
                if mandor_url.is_some() {
                    return Err("--mandor-url dobel".to_string());
                }
                i += 1;
                let value = args
                    .get(i)
                    .ok_or("--mandor-url butuh alamat bridge lokal")?;
                if value.starts_with("--") {
                    return Err(format!("--mandor-url butuh alamat, bukan flag: {value}"));
                }
                mandor_url = Some(value.clone());
            }
            "--mandor-token-file" if words.is_empty() => {
                if mandor_token_file.is_some() {
                    return Err("--mandor-token-file dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--mandor-token-file butuh path berkas")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--mandor-token-file butuh path, bukan flag: {value}"
                    ));
                }
                mandor_token_file = Some(value.clone());
            }
            "--" => {
                words.extend_from_slice(&args[i + 1..]);
                break;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    let sandbox_dir = sandbox_dir.ok_or("mandor wajib --sandbox DIR")?;
    let config = mandor_config(&mandor_url, &mandor_token_file)?
        .ok_or("mandor wajib --mandor-url http://127.0.0.1:PORT/plan")?;
    if words.is_empty() {
        return Err("mandor butuh tujuan, contoh: semar mandor --sandbox DIR --mandor-url http://127.0.0.1:8791/plan siapkan catatan rapat".to_string());
    }
    let goal = words.join(" ");
    let sandbox = Sandbox::open(&sandbox_dir)?;
    let engine = Engine::new(sandbox, apps, Box::new(SystemLauncher))?;
    let planner = HttpPlanner::new(config);
    let (plan, validated) = preview_plan(&engine, &planner, &goal)?;
    println!("{}", preview_display(&plan, &validated));
    print!("Ketik JALANKAN untuk menjalankan rencana ini, apa pun selain itu membatalkan: ");
    std::io::stdout().flush().ok();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| format!("tidak bisa membaca jawaban: {e}"))?;
    if answer.trim() != "JALANKAN" {
        println!("Rencana dibatalkan; tidak ada langkah yang dijalankan.");
        return Ok(());
    }
    let report = execute_plan(&engine, &plan, &mut |pending, command| {
        println!("\nLangkah berisiko: {command}");
        println!("Aksi persisnya:\n{}", pending.action_display);
        print!("Ketik SETUJUI untuk menjalankan sekali, apa pun selain itu berhenti: ");
        std::io::stdout().flush().ok();
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer).is_err() {
            return false;
        }
        answer.trim() == "SETUJUI"
    })?;
    println!("{}", report.display());
    if report.pending.is_some() {
        println!("Langkah berisiko tidak disetujui; rencana berhenti di situ.");
    }
    Ok(())
}

fn cmd_demo() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "semar-demo-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir(&dir).map_err(|e| format!("tidak bisa membuat folder demo: {e}"))?;
    let result = run_demo(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn run_demo(dir: &Path) -> Result<(), String> {
    let sandbox = Sandbox::open(dir)?;
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let launcher = RecordingLauncher::default();
    let engine = Engine::new(sandbox, apps, Box::new(launcher.clone()))?;

    let check = |label: &str, ok: bool| -> Result<(), String> {
        println!("[{}] {label}", if ok { "OK" } else { "GAGAL" });
        if ok {
            Ok(())
        } else {
            Err(format!("demo gagal: {label}"))
        }
    };

    println!("Demo SEMAR (sandbox sementara: {})", dir.display());

    let out = engine.handle_command("status");
    println!("> status\n{}", out.message);
    check(
        "status sepele langsung jalan tanpa izin",
        out.pending.is_none(),
    )?;

    let out = engine.handle_command("notifikasi halo dari SEMAR");
    println!("> notifikasi halo dari SEMAR\n{}", out.message);
    check("notifikasi sepele tanpa izin", out.pending.is_none())?;

    // Klasifikasi saja, tanpa resolusi DNS: demo tidak boleh bergantung
    // pada jaringan mesin ini. Pemeriksaan tujuan URL yang sebenarnya
    // terjadi saat perintah dijalankan, bukan saat diklasifikasikan.
    let names: BTreeSet<String> = ["contoh".to_string()].into_iter().collect();
    let (classification, _) = classify_command("buka https://example.com/", &names);
    println!("> buka https://example.com/\nKlasifikasi: {classification:?}");
    check(
        "buka URL berisiko dan menunggu persetujuan",
        classification == Classification::Risky && recording_calls(&launcher).is_empty(),
    )?;

    let out = engine.handle_command("hapus catatan.txt");
    println!("> hapus catatan.txt\n{}", out.message);
    check("hapus selalu BLOCK", out.classification == "BLOCK")?;

    let out = engine.handle_command("buat file catatan.txt halo dunia");
    println!("> buat file catatan.txt halo dunia\n{}", out.message);
    let pending = out
        .pending
        .clone()
        .ok_or("buat file seharusnya menunggu persetujuan")?;
    println!(
        "Aksi persis yang menunggu izin:\n{}",
        pending.action_display
    );
    check(
        "tulis file belum terjadi sebelum persetujuan",
        !dir.join("catatan.txt").exists(),
    )?;

    let message = engine.approve(&pending.hash)?;
    println!("Persetujuan dipakai: {message}");
    check(
        "file ada sesudah persetujuan",
        dir.join("catatan.txt").exists(),
    )?;

    let replay = engine.approve(&pending.hash);
    println!("Replay persetujuan yang sama: {:?}", replay.as_ref().err());
    check("replay persetujuan ditolak", replay.is_err())?;

    let out = engine.handle_command("baca catatan.txt");
    println!("> baca catatan.txt\n{}", out.message);
    check(
        "baca sandbox sepele tanpa izin",
        out.message.contains("halo dunia"),
    )?;

    // Berhenti darurat mencabut persetujuan yang menunggu.
    let out = engine.handle_command("buat file kedua.txt isi kedua");
    let pending2 = out.pending.ok_or("persetujuan kedua seharusnya ada")?;
    let out = engine.handle_command("berhenti");
    println!("> berhenti\n{}", out.message);
    check(
        "berhenti mencabut persetujuan menunggu",
        engine.approve(&pending2.hash).is_err() && !dir.join("kedua.txt").exists(),
    )?;
    let out = engine.handle_command("daftar file");
    check(
        "aksi baru diblokir selama berhenti",
        out.classification == "BLOCK",
    )?;
    let out = engine.handle_command("reset");
    println!("> reset\n{}", out.message);
    let reset_pending = out
        .pending
        .clone()
        .ok_or("reset seharusnya menunggu persetujuan")?;
    let out = engine.handle_command("daftar file");
    check(
        "reset belum aktif sebelum persetujuan",
        out.classification == "BLOCK",
    )?;
    engine.approve(&reset_pending.hash)?;
    let out = engine.handle_command("daftar file");
    println!("> daftar file\n{}", out.message);
    check(
        "reset mengaktifkan lagi sesudah persetujuan",
        out.classification == "SEPELE",
    )?;

    // Suara Bos mutlak: perintah berisiko yang diucapkan langsung
    // jalan, dan "setujui" menyetujui aksi teks yang menunggu.
    let out = engine.handle_command_source("Semar, status.", CommandSource::Voice);
    println!("> (suara) Semar, status.\n{}", out.message);
    check(
        "perintah suara sepele langsung jalan + jawaban lisan ada",
        out.classification == "SEPELE" && !out.speak.is_empty(),
    )?;
    let out = engine.handle_command_source(
        "Semar buat file suara.txt isi dari suara",
        CommandSource::Voice,
    );
    println!("> (suara) buat file suara.txt\n{}", out.message);
    check(
        "aksi berisiko dari suara langsung jalan (suara Bos mutlak)",
        out.pending.is_none() && dir.join("suara.txt").exists(),
    )?;
    let out = engine.handle_command("buat file menunggu.txt isi menunggu");
    check(
        "aksi berisiko dari teks tetap menunggu persetujuan",
        out.pending.is_some() && !dir.join("menunggu.txt").exists(),
    )?;
    let out = engine.handle_command_source("setujui", CommandSource::Voice);
    println!("> (suara) setujui\n{}", out.message);
    check(
        "kata setujui lewat suara menjalankan aksi yang menunggu",
        dir.join("menunggu.txt").exists(),
    )?;

    // Keadaan desktop: membaca sepele, mengaktifkan elemen berbahaya
    // dan tangkap layar berisiko. Di mesin tanpa program bantu X11
    // pembacaan gagal dengan pesan jelas, klasifikasinya tetap sepele.
    let out = engine.handle_command("daftar jendela");
    println!("> daftar jendela\n{}", out.message);
    check(
        "daftar jendela sepele tanpa izin",
        out.classification == "SEPELE" && out.pending.is_none(),
    )?;
    let out = engine.handle_command("volume status");
    println!("> volume status\n{}", out.message);
    check("volume status sepele", out.classification == "SEPELE")?;
    let out = engine.handle_command("aktifkan tombol Hapus Akun");
    println!("> aktifkan tombol Hapus Akun\n{}", out.message);
    check(
        "tombol berbahaya selalu BLOCK",
        out.classification == "BLOCK" && out.pending.is_none(),
    )?;
    let out = engine.handle_command("tangkap layar layar.png");
    println!("> tangkap layar layar.png\n{}", out.message);
    let shot_pending = out
        .pending
        .clone()
        .ok_or("tangkap layar seharusnya menunggu persetujuan")?;
    check(
        "tangkap layar berisiko dan belum menulis berkas",
        out.classification == "BERISIKO" && !dir.join("layar.png").exists(),
    )?;
    engine.reject(&shot_pending.hash);
    check(
        "tangkap layar yang dibatalkan tidak menulis berkas",
        !dir.join("layar.png").exists(),
    )?;

    // Mandor: rencana AI divalidasi seluruhnya, langkah berisiko
    // berhenti menunggu Bos, rencana berisi BLOCK ditolak utuh.
    struct DemoPlanner;
    impl semar::mandor::Planner for DemoPlanner {
        fn plan(
            &self,
            _request: &semar::mandor::PlanRequest,
        ) -> Result<semar::mandor::Plan, String> {
            Ok(semar::mandor::Plan {
                summary: "Siapkan catatan lalu tampilkan status.".to_string(),
                steps: vec![
                    "buat file rencana.txt isi dari Mandor".to_string(),
                    "status".to_string(),
                ],
            })
        }
    }
    let (plan, validated) = preview_plan(&engine, &DemoPlanner, "siapkan catatan")?;
    println!("{}", preview_display(&plan, &validated));
    check(
        "pratinjau Mandor belum menjalankan apa pun",
        !dir.join("rencana.txt").exists(),
    )?;
    let report = execute_plan(&engine, &plan, &mut |_, _| false)?;
    println!("{}", report.display());
    check(
        "langkah berisiko Mandor berhenti menunggu Bos",
        report.pending.is_some() && !dir.join("rencana.txt").exists(),
    )?;
    if let Some(pending) = &report.pending {
        engine.reject(&pending.hash);
    }
    let jahat = semar::mandor::Plan {
        summary: String::new(),
        steps: vec!["status".to_string(), "hapus catatan.txt".to_string()],
    };
    check(
        "rencana berisi BLOCK ditolak seluruhnya sebelum jalan",
        execute_plan(&engine, &jahat, &mut |_, _| true).is_err(),
    )?;

    println!(
        "Demo selesai: sepele tanpa izin, teks berisiko wajib izin, suara Bos mutlak, replay ditolak, Mandor berhenti di persetujuan Bos."
    );
    Ok(())
}

fn cmd_check(args: &[String]) -> Result<ExitCode, String> {
    let mut apps: BTreeMap<String, AllowApp> = BTreeMap::new();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--allow-app" if words.is_empty() => {
                i += 1;
                let value = args.get(i).ok_or("--allow-app butuh nama=/path/absolut")?;
                if value.starts_with("--") {
                    return Err(format!(
                        "--allow-app butuh nama=/path/absolut, bukan flag: {value}"
                    ));
                }
                parse_allow_app(value, &mut apps)?;
            }
            "--" => {
                words.extend_from_slice(&args[i + 1..]);
                break;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    if words.is_empty() {
        return Err("check butuh perintah, contoh: semar check status".to_string());
    }
    let input = words.join(" ");
    let names: BTreeSet<String> = apps.keys().cloned().collect();
    let (classification, action) = classify_command(&input, &names);
    println!("Perintah persis: {input}");
    match &classification {
        Classification::Trivial => {
            println!("Klasifikasi: SEPELE (langsung jalan tanpa izin)");
            if let Some(action) = action {
                println!("Aksi: {}", action.display_exact());
            }
            Ok(ExitCode::from(0))
        }
        Classification::Risky => {
            println!("Klasifikasi: BERISIKO (wajib persetujuan eksplisit sekali pakai)");
            if let Some(action) = action {
                println!("Aksi persis:\n{}", action.display_exact());
            }
            Ok(ExitCode::from(2))
        }
        Classification::Blocked(reason) => {
            println!("Klasifikasi: BLOCK ({reason})");
            Ok(ExitCode::from(3))
        }
    }
}

fn cmd_remote(action: &str, args: &[String]) -> Result<(), String> {
    let mut port: Option<u16> = None;
    let mut token: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if port.is_some() {
                    return Err("--port dobel".to_string());
                }
                i += 1;
                let value = args.get(i).ok_or("--port butuh angka")?;
                if value.starts_with("--") {
                    return Err(format!("--port butuh angka, bukan flag: {value}"));
                }
                port = Some(
                    value
                        .parse()
                        .map_err(|_| format!("port tidak valid: {value}"))?,
                );
            }
            "--token" => {
                i += 1;
                eprintln!(
                    "Peringatan: --token terlihat di daftar proses; pakai --token-file atau SEMAR_TOKEN."
                );
                token = Some(args.get(i).ok_or("--token butuh token sesi")?.clone());
            }
            "--token-file" => {
                if token.is_some() {
                    return Err("token dobel".to_string());
                }
                i += 1;
                let path = args.get(i).ok_or("--token-file butuh path berkas")?;
                if path.starts_with("--") {
                    return Err(format!("--token-file butuh path, bukan flag: {path}"));
                }
                // Baca terbatas: token sah 64 heksa; berkas raksasa
                // atau /dev/zero tidak boleh menghabiskan memori.
                let mut file = std::fs::File::open(path)
                    .map_err(|e| format!("tidak bisa membaca berkas token: {e}"))?;
                let mut content = String::new();
                Read::by_ref(&mut file)
                    .take(4096)
                    .read_to_string(&mut content)
                    .map_err(|e| format!("tidak bisa membaca berkas token: {e}"))?;
                token = Some(content.trim().to_string());
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        i += 1;
    }
    let port = port.ok_or("wajib --port N (dari keluaran semar serve)")?;
    let token = match token {
        Some(token) => token,
        None => std::env::var("SEMAR_TOKEN").map_err(|_| {
            "wajib --token-file BERKAS atau SEMAR_TOKEN (token sesi dari tautan HUD)".to_string()
        })?,
    };
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("token sesi harus 64 karakter heksa".to_string());
    }
    if port == 0 {
        return Err("port tidak valid: 0".to_string());
    }
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("tidak bisa menghubungi SEMAR di 127.0.0.1:{port}: {e}"))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .ok();
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(5)))
        .ok();
    let request = format!(
        "POST /{action} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
         Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("gagal mengirim: {e}"))?;
    let mut response = String::new();
    Read::by_ref(&mut stream)
        .take(64 * 1024)
        .read_to_string(&mut response)
        .map_err(|e| format!("gagal membaca jawaban: {e}"))?;
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(&response);
    println!("{body}");
    if response.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        Err(format!("SEMAR menolak {action}"))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<ExitCode, String> = match args.first().map(|s| s.as_str()) {
        Some("serve") => cmd_serve(&args[1..]).map(|_| ExitCode::from(0)),
        Some("mandor") => cmd_mandor(&args[1..]).map(|_| ExitCode::from(0)),
        Some("demo") => cmd_demo().map(|_| ExitCode::from(0)),
        Some("check") => cmd_check(&args[1..]),
        Some("say") => {
            let text = args[1..].join(" ");
            speak_system(&text).map(|_| ExitCode::from(0))
        }
        Some("voice-check") => {
            println!("Suara SEMAR:");
            println!("- Perintah suara: HUD browser Chrome/Edge (Web Speech API, id-ID), klik \"Bicara ke SEMAR\" sesudah semar serve.");
            println!("- Jawaban bersuara: speechSynthesis id-ID di HUD yang sama.");
            match system_tts_backend() {
                Some(backend) => println!("- TTS sistem untuk semar say: {backend} (terdeteksi)."),
                None => println!(
                    "- TTS sistem untuk semar say: tidak terdeteksi; suara HUD tetap bisa jalan."
                ),
            }
            println!("- Persetujuan aksi berisiko: suara Bos mutlak (langsung jalan / ucapkan setujui), atau klik di HUD.");
            Ok(ExitCode::from(0))
        }
        Some("tray") => {
            let state = semar::tray::TrayState::Idle;
            println!("{}", semar::tray::tray_summary(state, 0, false));
            for action in semar::tray::tray_menu(state) {
                println!("- {}", action.label());
            }
            println!("Tray hidup di HUD: judul tab + gunungan menunjukkan keadaan; panggil \"Semar\" untuk memerintah.");
            Ok(ExitCode::from(0))
        }
        Some("stop") => cmd_remote("stop", &args[1..]).map(|_| ExitCode::from(0)),
        Some("reset") => cmd_remote("reset", &args[1..]).map(|_| ExitCode::from(0)),
        Some("--help") | Some("-h") | Some("help") | None => {
            print_help();
            Ok(ExitCode::from(0))
        }
        Some(other) => Err(format!(
            "subperintah tidak dikenal: {other} (coba semar --help)"
        )),
    };
    match result {
        Ok(code) => code,
        Err(reason) => {
            eprintln!("Galat: {reason}");
            ExitCode::from(1)
        }
    }
}
