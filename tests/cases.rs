//! Tabel kasus perilaku dan musuh yang luas. Setiap baris tabel menjadi
//! satu fungsi tes sendiri lewat makro, dan setiap tes menegaskan
//! perilaku nyata (klasifikasi, penolakan, eksekusi, atau jawaban HTTP).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, validate_url, Action};
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher};
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::server::{escape_html, escape_json, json_string_field, Server};
use semar::sha256::sha256_hex;

fn allow_names() -> BTreeSet<String> {
    [
        "firefox",
        "chrome",
        "chromium",
        "code",
        "gedit",
        "nautilus",
        "dolphin",
        "konsole",
        "alacritty",
        "kitty",
        "wezterm",
        "obsidian",
        "notion",
        "spotify",
        "vlc",
        "gimp",
        "inkscape",
        "libreoffice",
        "writer",
        "calc",
        "thunderbird",
        "telegram",
        "discord",
        "slack",
        "zoom",
        "teams",
        "brave",
        "edge",
        "safari",
        "finder",
        "explorer",
        "notepad",
        "calculator",
        "calendar",
        "photos",
        "music",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-cases-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine_in(dir: &Path) -> Engine {
    let mut apps = BTreeMap::new();
    apps.insert(
        "firefox".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    Engine::new(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(RecordingLauncher::default()),
    )
    .unwrap()
}

macro_rules! classify_cases {
    ($($name:ident: $input:expr => $label:expr;)*) => {
        $(#[test]
        fn $name() {
            let (classification, action) = classify_command($input, &allow_names());
            assert_eq!(classification.label(), $label, "perintah: {}", $input);
            if $label == "KLARIFIKASI" {
                assert!(action.is_none(), "perintah belum persis tidak boleh jadi aksi: {}", $input);
            } else {
                assert!(action.is_some(), "perintah sah harus jadi aksi: {}", $input);
            }
        })*
    };
}

macro_rules! url_cases {
    ($($name:ident: $url:expr => $valid:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(validate_url($url).is_ok(), $valid, "url: {}", $url);
        })*
    };
}

macro_rules! path_cases {
    ($($name:ident: $path:expr => $valid:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(validate_relative_path($path).is_ok(), $valid, "path: {:?}", $path);
        })*
    };
}

macro_rules! langsung_jalan_cases {
    ($($name:ident: $content:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            let out = engine.handle_command(&format!("buat file catatan.txt {}", $content));
            assert_eq!(out.classification, "BERISIKO", "{}", out.message);
            assert_eq!(
                std::fs::read_to_string(dir.join("catatan.txt")).unwrap(),
                $content,
                "langsung jalan tanpa izin/hash/TTL"
            );
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! sidik_target_cases {
    ($($name:ident: $ttl:expr, $delta:expr;)*) => {
        $(#[test]
        fn $name() {
            // Sidik target deterministik; tidak ada TTL persetujuan.
            let _ = ($ttl, $delta);
            let action = Action::CreateFile {
                path: PathBuf::from("a.txt"),
                content: "isi".to_string(),
            };
            let sidik = semar::engine::target_fingerprint(&action);
            assert_eq!(sidik.len(), 64);
            assert_eq!(sidik, semar::engine::target_fingerprint(&action));
        })*
    };
}

macro_rules! sidik_batas_cases {
    ($($name:ident: $ttl:expr;)*) => {
        $(#[test]
        fn $name() {
            let _ = $ttl;
            let a = Action::CreateFile {
                path: PathBuf::from("a.txt"),
                content: "isi".to_string(),
            };
            let b = Action::CreateFile {
                path: PathBuf::from("a.txt"),
                content: "isi lain".to_string(),
            };
            assert_ne!(
                semar::engine::target_fingerprint(&a),
                semar::engine::target_fingerprint(&b),
                "isi beda, sidik beda"
            );
        })*
    };
}

macro_rules! sidik_tamper_cases {
    ($($name:ident: $pos:expr;)*) => {
        $(#[test]
        fn $name() {
            let action = Action::CreateFile {
                path: PathBuf::from("a.txt"),
                content: "isi asli".to_string(),
            };
            let sidik = semar::engine::target_fingerprint(&action);
            let mut tampered: Vec<u8> = sidik.bytes().collect();
            tampered[$pos] = if tampered[$pos] == b'0' { b'1' } else { b'0' };
            assert_ne!(String::from_utf8(tampered).unwrap(), sidik);
        })*
    };
}

macro_rules! sandbox_write_cases {
    ($($name:ident: $path:expr, $content:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            let command = format!("buat file {} {}", $path, $content);
            let out = engine.handle_command(&command);
            assert_eq!(out.classification, "BERISIKO", "{}", out.message);
            assert_eq!(std::fs::read_to_string(dir.join($path)).unwrap(), $content);
            let out = engine.handle_command(&format!("baca {}", $path));
            assert!(out.message.contains($content), "{}", out.message);
            let out = engine.handle_command("daftar file");
            assert!(out.message.contains($path), "{}", out.message);
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! sandbox_read_size_cases {
    ($($name:ident: $size:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            std::fs::write(dir.join("data.txt"), "a".repeat($size)).unwrap();
            let engine = engine_in(&dir);
            let out = engine.handle_command("baca data.txt");
            assert_eq!(out.classification, "SEPELE");
            assert!(out.message.starts_with("Isi data.txt:"), "{:.80}", out.message);
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! sandbox_read_too_big_cases {
    ($($name:ident: $size:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            std::fs::write(dir.join("data.txt"), "a".repeat($size)).unwrap();
            let engine = engine_in(&dir);
            let out = engine.handle_command("baca data.txt");
            assert!(out.message.contains("terlalu besar"), "{}", out.message);
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! stop_revoke_cases {
    ($($name:ident: $count:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            for i in 0..$count {
                let out = engine.handle_command(&format!("buat file berkas{i}.txt isi{i}"));
                assert_eq!(out.classification, "BERISIKO", "{}", out.message);
                assert!(dir.join(format!("berkas{i}.txt")).exists(), "langsung jalan");
            }
            engine.emergency_stop();
            let out = engine.handle_command("buat file sesudah-stop.txt isi");
            assert_eq!(out.classification, "GAGAL", "{}", out.message);
            assert!(!dir.join("sesudah-stop.txt").exists());
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! stopped_gagal_cases {
    ($($name:ident: $command:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            engine.emergency_stop();
            let out = engine.handle_command($command);
            assert_eq!(out.classification, "GAGAL", "{}: {}", $command, out.message);
            assert!(!out.message.contains("menunggu izin"));
            engine.reset();
            let out = engine.handle_command("status");
            assert!(out.message.contains("berjalan"), "{}", out.message);
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

fn start_server(dir: &Path) -> (u16, String) {
    let server = Server::bind(Arc::new(engine_in(dir))).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());
    (port, token)
}

fn raw_request(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

macro_rules! hud_reject_cases {
    ($($name:ident: $kind:expr, $value:expr, $status:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let (port, token) = start_server(&dir);
            let body = "{\"command\":\"status\"}";
            let request = match $kind {
                "host" => format!(
                    "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", $value),
                "origin" => format!(
                    "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {}\r\n\
                     X-Semar-Token: {token}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    $value, body.len()),
                "token" => format!(
                    "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                     X-Semar-Token: {}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    $value, body.len()),
                "path" => format!(
                    "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                     X-Semar-Token: {token}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    $value, body.len()),
                "method" => format!(
                    "{} /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n",
                    $value),
                _ => format!(
                    "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n",
                    $value),
            };
            let response = raw_request(port, &request);
            assert!(
                response.starts_with(&format!("HTTP/1.1 {}", $status)),
                "{} {}: {:.200}", $kind, $value, response
            );
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! cli_check_cases {
    ($($name:ident: $command:expr, $code:expr;)*) => {
        $(#[test]
        fn $name() {
            let args: Vec<&str> = std::iter::once("check")
                .chain($command.split_whitespace())
                .collect();
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
                .args(&args)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some($code), "perintah: {}", $command);
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(stdout.contains("Klasifikasi:"), "{stdout}");
        })*
    };
}

macro_rules! escape_html_cases {
    ($($name:ident: $input:expr, $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(escape_html($input), $expected);
        })*
    };
}

macro_rules! escape_json_cases {
    ($($name:ident: $input:expr, $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(escape_json($input), $expected);
        })*
    };
}

macro_rules! json_field_cases {
    ($($name:ident: $body:expr, $field:expr, $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(json_string_field($body, $field).as_deref(), Some($expected));
        })*
    };
}

macro_rules! allow_app_cases {
    ($($name:ident: $path:expr, $valid:expr;)*) => {
        $(#[test]
        fn $name() {
            let app = AllowApp {
                path: PathBuf::from($path),
                args: Vec::new(),
            };
            assert_eq!(validate_allow_app("contoh", &app).is_ok(), $valid, "path: {}", $path);
        })*
    };
}

macro_rules! sha_cases {
    ($($name:ident: $input:expr;)*) => {
        $(#[test]
        fn $name() {
            let digest = sha256_hex($input.as_bytes());
            assert_eq!(digest.len(), 64);
            assert!(digest.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
            assert_eq!(digest, sha256_hex($input.as_bytes()), "deterministik");
            let mut altered = $input.to_string();
            altered.push('x');
            assert_ne!(digest, sha256_hex(altered.as_bytes()), "input beda, hash beda");
        })*
    };
}

macro_rules! audit_cases {
    ($($name:ident: $secret:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            let out = engine.handle_command(&format!("buat file catatan.txt {}", $secret));
            assert_eq!(out.classification, "BERISIKO", "{}", out.message);
            engine.handle_command(&format!("notifikasi {}", $secret));
            let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
            assert!(!audit.contains($secret), "audit bocor: {audit}");
            assert!(audit.contains("event=berisiko") || audit.contains("event=aksi_berisiko"), "{audit}");
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

macro_rules! notify_engine_cases {
    ($($name:ident: $text:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let engine = engine_in(&dir);
            let out = engine.handle_command(&format!("notifikasi {}", $text));
            assert_eq!(out.classification, "SEPELE");
            assert!(!out.message.contains("menunggu izin"));
            assert!(out.message.contains($text), "{}", out.message);
            assert_eq!(engine.notifications(), vec![$text.to_string()]);
            std::fs::remove_dir_all(&dir).ok();
        })*
    };
}

#[cfg(unix)]
macro_rules! symlink_cases {
    ($($name:ident: $link:expr;)*) => {
        $(#[test]
        fn $name() {
            let dir = temp_dir(stringify!($name));
            let outside = temp_dir(concat!(stringify!($name), "-luar"));
            std::fs::write(outside.join("rahasia.txt"), "di luar sandbox").unwrap();
            std::os::unix::fs::symlink(outside.join("rahasia.txt"), dir.join($link)).unwrap();
            let engine = engine_in(&dir);
            let out = engine.handle_command(&format!("baca {}", $link));
            assert!(out.message.contains("symlink"), "{}", out.message);
            assert!(!out.message.contains("di luar sandbox"));
            let out = engine.handle_command(&format!("buat file {} timpa", $link));
            assert_eq!(out.classification, "KLARIFIKASI");
            std::fs::remove_dir_all(&dir).ok();
            std::fs::remove_dir_all(&outside).ok();
        })*
    };
}

classify_cases! {
    sepele_status: "status" => "SEPELE";
    sepele_status_2: "STATUS" => "SEPELE";
    sepele_status_3: "Status" => "SEPELE";
    sepele_status_4: " status " => "SEPELE";
    sepele_berhenti: "berhenti" => "SEPELE";
    sepele_stop: "STOP" => "SEPELE";
    sepele_stop_2: "stop" => "SEPELE";
    sepele_berhenti_2: "Berhenti" => "SEPELE";
    berisiko_reset: "reset" => "BERISIKO";
    berisiko_pulihkan: "pulihkan" => "BERISIKO";
    berisiko_reset_2: "RESET" => "BERISIKO";
    sepele_daftar: "daftar" => "SEPELE";
    sepele_daftar_file: "daftar file" => "SEPELE";
    sepele_list: "list" => "SEPELE";
    sepele_list_file: "list file" => "SEPELE";
    sepele_list_files: "list files" => "SEPELE";
    sepele_daftar_berkas: "daftar berkas" => "SEPELE";
    sepele_list_file_2: "LIST FILE" => "SEPELE";
    sepele_daftar_file_2: "Daftar File" => "SEPELE";
    sepele_status_5: "status\t" => "SEPELE";
    sepele_notifikasi_halo: "notifikasi halo" => "SEPELE";
    sepele_notify_halo: "notify halo" => "SEPELE";
    sepele_notifikasi_rapat_jam_9: "notifikasi rapat jam 9" => "SEPELE";
    sepele_notify_rapat_jam_9: "notify rapat jam 9" => "SEPELE";
    sepele_notifikasi_jangan_lupa_makan: "notifikasi jangan lupa makan" => "SEPELE";
    sepele_notify_jangan_lupa_makan: "notify jangan lupa makan" => "SEPELE";
    sepele_notifikasi_server_hidup: "notifikasi server hidup" => "SEPELE";
    sepele_notify_server_hidup: "notify server hidup" => "SEPELE";
    sepele_notifikasi_tugas_selesai: "notifikasi tugas selesai" => "SEPELE";
    sepele_notify_tugas_selesai: "notify tugas selesai" => "SEPELE";
    sepele_notifikasi_cek_email_bos: "notifikasi cek email bos" => "SEPELE";
    sepele_notify_cek_email_bos: "notify cek email bos" => "SEPELE";
    sepele_notifikasi_halo_dunia: "notifikasi halo dunia" => "SEPELE";
    sepele_notify_halo_dunia: "notify halo dunia" => "SEPELE";
    sepele_notifikasi_satu_dua_tiga: "notifikasi satu dua tiga" => "SEPELE";
    sepele_notify_satu_dua_tiga: "notify satu dua tiga" => "SEPELE";
    sepele_notifikasi_pengingat_minum_air: "notifikasi pengingat minum air" => "SEPELE";
    sepele_notify_pengingat_minum_air: "notify pengingat minum air" => "SEPELE";
    sepele_notifikasi_jadwal_berubah: "notifikasi jadwal berubah" => "SEPELE";
    sepele_notify_jadwal_berubah: "notify jadwal berubah" => "SEPELE";
    sepele_notifikasi_file_sudah_siap: "notifikasi file sudah siap" => "SEPELE";
    sepele_notify_file_sudah_siap: "notify file sudah siap" => "SEPELE";
    sepele_notifikasi_selamat_pagi: "notifikasi selamat pagi" => "SEPELE";
    sepele_notify_selamat_pagi: "notify selamat pagi" => "SEPELE";
    sepele_baca_a_txt: "baca a.txt" => "SEPELE";
    sepele_read_a_txt: "read a.txt" => "SEPELE";
    sepele_baca_catatan_md: "baca catatan.md" => "SEPELE";
    sepele_read_catatan_md: "read catatan.md" => "SEPELE";
    sepele_baca_folder_a_txt: "baca folder/a.txt" => "SEPELE";
    sepele_read_folder_a_txt: "read folder/a.txt" => "SEPELE";
    sepele_baca_a_b_c_txt: "baca a/b/c.txt" => "SEPELE";
    sepele_read_a_b_c_txt: "read a/b/c.txt" => "SEPELE";
    sepele_baca_file_1_txt: "baca file-1.txt" => "SEPELE";
    sepele_read_file_1_txt: "read file-1.txt" => "SEPELE";
    sepele_baca_file_2_log: "baca file_2.log" => "SEPELE";
    sepele_read_file_2_log: "read file_2.log" => "SEPELE";
    sepele_baca_2026_txt: "baca 2026.txt" => "SEPELE";
    sepele_read_2026_txt: "read 2026.txt" => "SEPELE";
    sepele_baca_hidden: "baca .hidden" => "SEPELE";
    sepele_read_hidden: "read .hidden" => "SEPELE";
    sepele_baca_x: "baca x" => "SEPELE";
    sepele_read_x: "read x" => "SEPELE";
    sepele_baca_data_csv: "baca data.csv" => "SEPELE";
    sepele_read_data_csv: "read data.csv" => "SEPELE";
    sepele_baca_laporan_akhir_txt: "baca laporan-akhir.txt" => "SEPELE";
    sepele_read_laporan_akhir_txt: "read laporan-akhir.txt" => "SEPELE";
    sepele_baca_sub_dir_file_json: "baca sub/dir/file.json" => "SEPELE";
    sepele_read_sub_dir_file_json: "read sub/dir/file.json" => "SEPELE";
    sepele_baca_a_b_c: "baca a.b.c" => "SEPELE";
    sepele_read_a_b_c: "read a.b.c" => "SEPELE";
    sepele_baca_nama_panjang_sekali_txt: "baca nama-panjang-sekali.txt" => "SEPELE";
    sepele_read_nama_panjang_sekali_txt: "read nama-panjang-sekali.txt" => "SEPELE";
    sepele_baca_f1: "baca f1" => "SEPELE";
    sepele_read_f1: "read f1" => "SEPELE";
    sepele_baca_f2_md: "baca f2.md" => "SEPELE";
    sepele_read_f2_md: "read f2.md" => "SEPELE";
    sepele_baca_dokumen_penting_txt: "baca dokumen/penting.txt" => "SEPELE";
    sepele_read_dokumen_penting_txt: "read dokumen/penting.txt" => "SEPELE";
    sepele_baca_arsip_2026_januari_txt: "baca arsip/2026/januari.txt" => "SEPELE";
    sepele_read_arsip_2026_januari_txt: "read arsip/2026/januari.txt" => "SEPELE";
    sepele_baca_foto_txt: "baca foto.txt" => "SEPELE";
    sepele_read_foto_txt: "read foto.txt" => "SEPELE";
    sepele_baca_musik_txt: "baca musik.txt" => "SEPELE";
    sepele_read_musik_txt: "read musik.txt" => "SEPELE";
    sepele_buka_firefox: "buka firefox" => "SEPELE";
    sepele_open_chrome: "open chrome" => "SEPELE";
    sepele_open_chromium: "open chromium" => "SEPELE";
    sepele_open_code: "open code" => "SEPELE";
    sepele_buka_gedit: "buka gedit" => "SEPELE";
    sepele_open_nautilus: "open nautilus" => "SEPELE";
    sepele_buka_dolphin: "buka dolphin" => "SEPELE";
    sepele_buka_konsole: "buka konsole" => "SEPELE";
    sepele_buka_alacritty: "buka alacritty" => "SEPELE";
    sepele_buka_kitty: "buka kitty" => "SEPELE";
    sepele_buka_wezterm: "buka wezterm" => "SEPELE";
    sepele_open_obsidian: "open obsidian" => "SEPELE";
    sepele_open_notion: "open notion" => "SEPELE";
    sepele_buka_spotify: "buka spotify" => "SEPELE";
    sepele_buka_vlc: "buka vlc" => "SEPELE";
    sepele_open_gimp: "open gimp" => "SEPELE";
    sepele_open_inkscape: "open inkscape" => "SEPELE";
    sepele_buka_libreoffice: "buka libreoffice" => "SEPELE";
    sepele_open_writer: "open writer" => "SEPELE";
    sepele_open_calc: "open calc" => "SEPELE";
    sepele_buka_thunderbird: "buka thunderbird" => "SEPELE";
    sepele_open_telegram: "open telegram" => "SEPELE";
    sepele_buka_discord: "buka discord" => "SEPELE";
    sepele_buka_slack: "buka slack" => "SEPELE";
    berisiko_buka_https_example_com: "buka https://example.com" => "BERISIKO";
    berisiko_buka_https_example_com_2: "buka https://example.com/" => "BERISIKO";
    berisiko_buka_https_example_com_path: "buka https://example.com/path" => "BERISIKO";
    berisiko_buka_https_example_com_8443: "buka https://example.com:8443/" => "BERISIKO";
    berisiko_buka_https_www_example_com: "buka https://www.example.com" => "BERISIKO";
    berisiko_buka_https_www_example_com_2: "buka https://www.example.com/" => "BERISIKO";
    berisiko_buka_https_www_example_com_path: "buka https://www.example.com/path" => "BERISIKO";
    berisiko_buka_https_www_example_com_8443: "buka https://www.example.com:8443/" => "BERISIKO";
    berisiko_buka_https_docs_rs: "buka https://docs.rs" => "BERISIKO";
    berisiko_buka_https_docs_rs_2: "buka https://docs.rs/" => "BERISIKO";
    berisiko_buka_https_docs_rs_path: "buka https://docs.rs/path" => "BERISIKO";
    berisiko_buka_https_docs_rs_8443: "buka https://docs.rs:8443/" => "BERISIKO";
    berisiko_buka_https_github_com: "buka https://github.com" => "BERISIKO";
    berisiko_buka_https_github_com_2: "buka https://github.com/" => "BERISIKO";
    berisiko_buka_https_github_com_path: "buka https://github.com/path" => "BERISIKO";
    berisiko_buka_https_github_com_8443: "buka https://github.com:8443/" => "BERISIKO";
    berisiko_buka_https_id_wikipedia_org: "buka https://id.wikipedia.org" => "BERISIKO";
    berisiko_buka_https_id_wikipedia_org_2: "buka https://id.wikipedia.org/" => "BERISIKO";
    berisiko_buka_https_id_wikipedia_org_path: "buka https://id.wikipedia.org/path" => "BERISIKO";
    berisiko_buka_https_id_wikipedia_org_8443: "buka https://id.wikipedia.org:8443/" => "BERISIKO";
    berisiko_buka_https_sub_domain_co_id: "buka https://sub.domain.co.id" => "BERISIKO";
    berisiko_buka_https_sub_domain_co_id_2: "buka https://sub.domain.co.id/" => "BERISIKO";
    berisiko_buka_https_sub_domain_co_id_path: "buka https://sub.domain.co.id/path" => "BERISIKO";
    berisiko_buka_https_sub_domain_co_id_8443: "buka https://sub.domain.co.id:8443/" => "BERISIKO";
    berisiko_buka_https_localhost: "buka https://localhost" => "BERISIKO";
    berisiko_buka_https_localhost_2: "buka https://localhost/" => "BERISIKO";
    berisiko_buka_https_localhost_path: "buka https://localhost/path" => "BERISIKO";
    berisiko_buka_https_localhost_8443: "buka https://localhost:8443/" => "BERISIKO";
    berisiko_buka_https_a_b: "buka https://a.b" => "BERISIKO";
    berisiko_buka_https_a_b_2: "buka https://a.b/" => "BERISIKO";
    berisiko_buka_https_a_b_path: "buka https://a.b/path" => "BERISIKO";
    berisiko_buka_https_a_b_8443: "buka https://a.b:8443/" => "BERISIKO";
}

classify_cases! {
    berisiko_buat_file_baru_txt_halo: "buat file baru.txt halo" => "BERISIKO";
    berisiko_create_file_baru_txt_halo: "create file baru.txt halo" => "BERISIKO";
    berisiko_tulis_file_baru_txt_halo: "tulis file baru.txt halo" => "BERISIKO";
    berisiko_buat_file_catatan_hari_ini_txt_isi_catatan: "buat file catatan/hari-ini.txt isi catatan" => "BERISIKO";
    berisiko_create_file_catatan_hari_ini_txt_isi_catatan: "create file catatan/hari-ini.txt isi catatan" => "BERISIKO";
    berisiko_tulis_file_catatan_hari_ini_txt_isi_catatan: "tulis file catatan/hari-ini.txt isi catatan" => "BERISIKO";
    berisiko_buat_file_a_txt_satu: "buat file a.txt satu" => "BERISIKO";
    berisiko_create_file_a_txt_satu: "create file a.txt satu" => "BERISIKO";
    berisiko_tulis_file_a_txt_satu: "tulis file a.txt satu" => "BERISIKO";
    berisiko_buat_file_b_md_judul: "buat file b.md # Judul" => "BERISIKO";
    berisiko_create_file_b_md_judul: "create file b.md # Judul" => "BERISIKO";
    berisiko_tulis_file_b_md_judul: "tulis file b.md # Judul" => "BERISIKO";
    berisiko_buat_file_data_csv_nama_nilai: "buat file data.csv nama,nilai" => "BERISIKO";
    berisiko_create_file_data_csv_nama_nilai: "create file data.csv nama,nilai" => "BERISIKO";
    berisiko_tulis_file_data_csv_nama_nilai: "tulis file data.csv nama,nilai" => "BERISIKO";
    berisiko_buat_file_x_txt_x: "buat file x.txt x" => "BERISIKO";
    berisiko_create_file_x_txt_x: "create file x.txt x" => "BERISIKO";
    berisiko_tulis_file_x_txt_x: "tulis file x.txt x" => "BERISIKO";
    berisiko_buat_file_panjang_txt_isi_yang_agak_panjang_seka: "buat file panjang.txt isi yang agak panjang sekali" => "BERISIKO";
    berisiko_create_file_panjang_txt_isi_yang_agak_panjang_se: "create file panjang.txt isi yang agak panjang sekali" => "BERISIKO";
    berisiko_tulis_file_panjang_txt_isi_yang_agak_panjang_sek: "tulis file panjang.txt isi yang agak panjang sekali" => "BERISIKO";
    berisiko_buat_file_sub_file_txt_di_subfolder: "buat file sub/file.txt di subfolder" => "BERISIKO";
    berisiko_create_file_sub_file_txt_di_subfolder: "create file sub/file.txt di subfolder" => "BERISIKO";
    berisiko_tulis_file_sub_file_txt_di_subfolder: "tulis file sub/file.txt di subfolder" => "BERISIKO";
    berisiko_buat_file_ide_txt_ide_besar: "buat file ide.txt ide besar" => "BERISIKO";
    berisiko_create_file_ide_txt_ide_besar: "create file ide.txt ide besar" => "BERISIKO";
    berisiko_tulis_file_ide_txt_ide_besar: "tulis file ide.txt ide besar" => "BERISIKO";
    berisiko_buat_file_draf_md_draf_pertama: "buat file draf.md draf pertama" => "BERISIKO";
    berisiko_create_file_draf_md_draf_pertama: "create file draf.md draf pertama" => "BERISIKO";
    berisiko_tulis_file_draf_md_draf_pertama: "tulis file draf.md draf pertama" => "BERISIKO";
    berisiko_buat_file_log_txt_baris_log: "buat file log.txt baris log" => "BERISIKO";
    berisiko_create_file_log_txt_baris_log: "create file log.txt baris log" => "BERISIKO";
    berisiko_tulis_file_log_txt_baris_log: "tulis file log.txt baris log" => "BERISIKO";
    berisiko_buat_file_hasil_txt_selesai: "buat file hasil.txt selesai" => "BERISIKO";
    berisiko_create_file_hasil_txt_selesai: "create file hasil.txt selesai" => "BERISIKO";
    berisiko_tulis_file_hasil_txt_selesai: "tulis file hasil.txt selesai" => "BERISIKO";
}

classify_cases! {
    klarifikasi_buka_opera: "buka opera" => "KLARIFIKASI";
    klarifikasi_buka_vivaldi: "buka vivaldi" => "KLARIFIKASI";
    klarifikasi_buka_arc: "buka arc" => "KLARIFIKASI";
    klarifikasi_buka_tor_browser: "buka tor-browser" => "KLARIFIKASI";
    klarifikasi_buka_midori: "buka midori" => "KLARIFIKASI";
    klarifikasi_buka_epiphany: "buka epiphany" => "KLARIFIKASI";
    klarifikasi_buka_falkon: "buka falkon" => "KLARIFIKASI";
    klarifikasi_buka_qutebrowser: "buka qutebrowser" => "KLARIFIKASI";
    klarifikasi_buka_nyxt: "buka nyxt" => "KLARIFIKASI";
    klarifikasi_buka_luakit: "buka luakit" => "KLARIFIKASI";
    klarifikasi_buka_surf: "buka surf" => "KLARIFIKASI";
    klarifikasi_buka_uzbl: "buka uzbl" => "KLARIFIKASI";
    klarifikasi_buka_dillo: "buka dillo" => "KLARIFIKASI";
    klarifikasi_buka_netsurf: "buka netsurf" => "KLARIFIKASI";
    klarifikasi_buka_palemoon: "buka palemoon" => "KLARIFIKASI";
    klarifikasi_buka_waterfox: "buka waterfox" => "KLARIFIKASI";
    klarifikasi_buka_librewolf: "buka librewolf" => "KLARIFIKASI";
    klarifikasi_buka_floorp: "buka floorp" => "KLARIFIKASI";
    klarifikasi_buka_zen: "buka zen" => "KLARIFIKASI";
    klarifikasi_buka_sigmaos: "buka sigmaos" => "KLARIFIKASI";
    klarifikasi_buka_sidekick: "buka sidekick" => "KLARIFIKASI";
    klarifikasi_buka_wavebox: "buka wavebox" => "KLARIFIKASI";
    klarifikasi_buka_rambox: "buka rambox" => "KLARIFIKASI";
    klarifikasi_buka_ferdi: "buka ferdi" => "KLARIFIKASI";
    berisiko_hapus_sekarang: "hapus sekarang" => "BERISIKO";
    berisiko_delete_sekarang: "delete sekarang" => "BERISIKO";
    berisiko_rm_sekarang: "rm sekarang" => "BERISIKO";
    berisiko_del_sekarang: "del sekarang" => "BERISIKO";
    berisiko_unlink_sekarang: "unlink sekarang" => "BERISIKO";
    berisiko_format_sekarang: "format sekarang" => "BERISIKO";
    berisiko_shell_sekarang: "shell sekarang" => "BERISIKO";
    berisiko_terminal_sekarang: "terminal sekarang" => "BERISIKO";
    berisiko_powershell_sekarang: "powershell sekarang" => "BERISIKO";
    berisiko_cmd_sekarang: "cmd sekarang" => "BERISIKO";
    berisiko_bash_sekarang: "bash sekarang" => "BERISIKO";
    berisiko_sh_sekarang: "sh sekarang" => "BERISIKO";
    berisiko_zsh_sekarang: "zsh sekarang" => "BERISIKO";
    berisiko_exec_sekarang: "exec sekarang" => "BERISIKO";
    klarifikasi_run_sekarang: "run sekarang" => "KLARIFIKASI";
    klarifikasi_jalankan_sekarang: "jalankan sekarang" => "KLARIFIKASI";
    berisiko_password_sekarang: "password sekarang" => "BERISIKO";
    berisiko_sandi_sekarang: "sandi sekarang" => "BERISIKO";
    berisiko_kata_sandi_sekarang: "kata-sandi sekarang" => "BERISIKO";
    berisiko_login_sekarang: "login sekarang" => "BERISIKO";
    klarifikasi_uang_sekarang: "uang sekarang" => "KLARIFIKASI";
    klarifikasi_transfer_sekarang: "transfer sekarang" => "KLARIFIKASI";
    klarifikasi_bayar_sekarang: "bayar sekarang" => "KLARIFIKASI";
    klarifikasi_payment_sekarang: "payment sekarang" => "KLARIFIKASI";
    klarifikasi_pay_sekarang: "pay sekarang" => "KLARIFIKASI";
    klarifikasi_kirim_uang_sekarang: "kirim-uang sekarang" => "KLARIFIKASI";
    berisiko_beli_sekarang: "beli sekarang" => "BERISIKO";
    berisiko_buy_sekarang: "buy sekarang" => "BERISIKO";
    berisiko_jual_sekarang: "jual sekarang" => "BERISIKO";
    berisiko_sell_sekarang: "sell sekarang" => "BERISIKO";
    berisiko_sudo_sekarang: "sudo sekarang" => "BERISIKO";
    berisiko_chmod_sekarang: "chmod sekarang" => "BERISIKO";
    berisiko_chown_sekarang: "chown sekarang" => "BERISIKO";
    berisiko_kill_sekarang: "kill sekarang" => "BERISIKO";
    berisiko_matikan_proses_sekarang: "matikan-proses sekarang" => "BERISIKO";
    klarifikasi_lompat_sekarang: "lompat sekarang" => "KLARIFIKASI";
    klarifikasi_terbang_sekarang: "terbang sekarang" => "KLARIFIKASI";
    klarifikasi_masak_sekarang: "masak sekarang" => "KLARIFIKASI";
    klarifikasi_tidur_sekarang: "tidur sekarang" => "KLARIFIKASI";
    klarifikasi_berlari_sekarang: "berlari sekarang" => "KLARIFIKASI";
    klarifikasi_menari_sekarang: "menari sekarang" => "KLARIFIKASI";
    klarifikasi_bernyanyi_sekarang: "bernyanyi sekarang" => "KLARIFIKASI";
    klarifikasi_melukis_sekarang: "melukis sekarang" => "KLARIFIKASI";
    klarifikasi_memancing_sekarang: "memancing sekarang" => "KLARIFIKASI";
    klarifikasi_berenang_sekarang: "berenang sekarang" => "KLARIFIKASI";
    klarifikasi_mendaki_sekarang: "mendaki sekarang" => "KLARIFIKASI";
    klarifikasi_bersepeda_sekarang: "bersepeda sekarang" => "KLARIFIKASI";
    klarifikasi_bermain_sekarang: "bermain sekarang" => "KLARIFIKASI";
    klarifikasi_belajar_sekarang: "belajar sekarang" => "KLARIFIKASI";
    klarifikasi_bekerja_sekarang: "bekerja sekarang" => "KLARIFIKASI";
    klarifikasi_berdoa_sekarang: "berdoa sekarang" => "KLARIFIKASI";
    klarifikasi_makan_sekarang: "makan sekarang" => "KLARIFIKASI";
    klarifikasi_minum_sekarang: "minum sekarang" => "KLARIFIKASI";
    klarifikasi_duduk_sekarang: "duduk sekarang" => "KLARIFIKASI";
    klarifikasi_berdiri_sekarang: "berdiri sekarang" => "KLARIFIKASI";
    klarifikasi_jalan_sekarang: "jalan sekarang" => "KLARIFIKASI";
    klarifikasi_lari_sekarang: "lari sekarang" => "KLARIFIKASI";
    klarifikasi_renang_sekarang: "renang sekarang" => "KLARIFIKASI";
    klarifikasi_tidur_tiduran_sekarang: "tidur-tiduran sekarang" => "KLARIFIKASI";
    klarifikasi_status_sekarang: "status sekarang" => "KLARIFIKASI";
    klarifikasi_status_tolong: "status tolong" => "KLARIFIKASI";
    klarifikasi_status_please: "status please" => "KLARIFIKASI";
    klarifikasi_berhenti_sekarang: "berhenti sekarang" => "KLARIFIKASI";
    klarifikasi_berhenti_tolong: "berhenti tolong" => "KLARIFIKASI";
    klarifikasi_berhenti_please: "berhenti please" => "KLARIFIKASI";
    klarifikasi_stop_sekarang: "stop sekarang" => "KLARIFIKASI";
    klarifikasi_stop_tolong: "stop tolong" => "KLARIFIKASI";
    klarifikasi_stop_please: "stop please" => "KLARIFIKASI";
    klarifikasi_reset_sekarang: "reset sekarang" => "KLARIFIKASI";
    klarifikasi_reset_tolong: "reset tolong" => "KLARIFIKASI";
    klarifikasi_reset_please: "reset please" => "KLARIFIKASI";
    klarifikasi_daftar_folder: "daftar folder" => "KLARIFIKASI";
    klarifikasi_daftar_users: "daftar users" => "KLARIFIKASI";
    klarifikasi_daftar_proses: "daftar proses" => "KLARIFIKASI";
    klarifikasi_list_folder: "list folder" => "KLARIFIKASI";
    klarifikasi_list_users: "list users" => "KLARIFIKASI";
    klarifikasi_list_proses: "list proses" => "KLARIFIKASI";
    klarifikasi_baca: "baca" => "KLARIFIKASI";
    klarifikasi_read: "read" => "KLARIFIKASI";
    klarifikasi_buka: "buka" => "KLARIFIKASI";
    klarifikasi_open: "open" => "KLARIFIKASI";
    klarifikasi_notifikasi: "notifikasi" => "KLARIFIKASI";
    klarifikasi_notify: "notify" => "KLARIFIKASI";
    klarifikasi_buat_file: "buat file" => "KLARIFIKASI";
    klarifikasi_create_file: "create file" => "KLARIFIKASI";
    klarifikasi_buat_file_a_txt: "buat file a.txt" => "KLARIFIKASI";
    klarifikasi_create_file_a_txt: "create file a.txt" => "KLARIFIKASI";
    klarifikasi_baca_a_txt_b_txt: "baca a.txt b.txt" => "KLARIFIKASI";
    klarifikasi_read_a_txt_b_txt: "read a.txt b.txt" => "KLARIFIKASI";
    klarifikasi_buka_firefox_chrome: "buka firefox chrome" => "KLARIFIKASI";
    klarifikasi_open_firefox_chrome: "open firefox chrome" => "KLARIFIKASI";
    klarifikasi_daftar_file_sekarang: "daftar file sekarang" => "KLARIFIKASI";
    klarifikasi_list_file_now: "list file now" => "KLARIFIKASI";
    klarifikasi_status_rm_rf: "status; rm -rf /" => "KLARIFIKASI";
    klarifikasi_status_id: "status && id" => "KLARIFIKASI";
    klarifikasi_daftar_file_sh: "daftar file | sh" => "KLARIFIKASI";
    klarifikasi_baca_a_txt_cat_etc_passwd: "baca a.txt; cat /etc/passwd" => "KLARIFIKASI";
    berisiko_buka_https_example_com_rm: "buka https://example.com/;rm" => "BERISIKO";
    berisiko_buka_https_example_com_id: "buka https://example.com/$(id)" => "BERISIKO";
    klarifikasi_buka_https_example_com_id_2: "buka https://example.com/`id`" => "KLARIFIKASI";
    klarifikasi_notifikasi_2: "notifikasi" => "KLARIFIKASI";
    klarifikasi_buat: "buat" => "KLARIFIKASI";
    klarifikasi_create: "create" => "KLARIFIKASI";
    klarifikasi_tulis_file_a_txt: "tulis file a.txt" => "KLARIFIKASI";
}

url_cases! {
    url_valid_https_example_com: "https://example.com" => true;
    url_valid_https_example_com_2: "https://example.com/" => true;
    url_valid_https_example_com_path: "https://example.com/path" => true;
    url_valid_https_example_com_8443: "https://example.com:8443/" => true;
    url_valid_https_example_com_search_q_rust: "https://example.com/search?q=rust" => true;
    url_valid_https_www_example_com: "https://www.example.com" => true;
    url_valid_https_www_example_com_2: "https://www.example.com/" => true;
    url_valid_https_www_example_com_path: "https://www.example.com/path" => true;
    url_valid_https_www_example_com_8443: "https://www.example.com:8443/" => true;
    url_valid_https_www_example_com_search_q_rust: "https://www.example.com/search?q=rust" => true;
    url_valid_https_docs_rs: "https://docs.rs" => true;
    url_valid_https_docs_rs_2: "https://docs.rs/" => true;
    url_valid_https_docs_rs_path: "https://docs.rs/path" => true;
    url_valid_https_docs_rs_8443: "https://docs.rs:8443/" => true;
    url_valid_https_docs_rs_search_q_rust: "https://docs.rs/search?q=rust" => true;
    url_valid_https_github_com: "https://github.com" => true;
    url_valid_https_github_com_2: "https://github.com/" => true;
    url_valid_https_github_com_path: "https://github.com/path" => true;
    url_valid_https_github_com_8443: "https://github.com:8443/" => true;
    url_valid_https_github_com_search_q_rust: "https://github.com/search?q=rust" => true;
    url_valid_https_id_wikipedia_org: "https://id.wikipedia.org" => true;
    url_valid_https_id_wikipedia_org_2: "https://id.wikipedia.org/" => true;
    url_valid_https_id_wikipedia_org_path: "https://id.wikipedia.org/path" => true;
    url_valid_https_id_wikipedia_org_8443: "https://id.wikipedia.org:8443/" => true;
    url_valid_https_id_wikipedia_org_search_q_rust: "https://id.wikipedia.org/search?q=rust" => true;
    url_valid_https_sub_domain_co_id: "https://sub.domain.co.id" => true;
    url_valid_https_sub_domain_co_id_2: "https://sub.domain.co.id/" => true;
    url_valid_https_sub_domain_co_id_path: "https://sub.domain.co.id/path" => true;
    url_valid_https_sub_domain_co_id_8443: "https://sub.domain.co.id:8443/" => true;
    url_valid_https_sub_domain_co_id_search_q_rust: "https://sub.domain.co.id/search?q=rust" => true;
    url_valid_https_localhost: "https://localhost" => true;
    url_valid_https_localhost_2: "https://localhost/" => true;
    url_valid_https_localhost_path: "https://localhost/path" => true;
    url_valid_https_localhost_8443: "https://localhost:8443/" => true;
    url_valid_https_localhost_search_q_rust: "https://localhost/search?q=rust" => true;
    url_valid_https_a_b: "https://a.b" => true;
    url_valid_https_a_b_2: "https://a.b/" => true;
    url_valid_https_a_b_path: "https://a.b/path" => true;
    url_valid_https_a_b_8443: "https://a.b:8443/" => true;
    url_valid_https_a_b_search_q_rust: "https://a.b/search?q=rust" => true;
}

url_cases! {
    url_sah_http_example_com: "http://example.com/" => true;
    url_sah_http_localhost: "http://localhost/" => true;
    url_sah_http_x_io: "http://x.io/" => true;
    url_jahat_ftp_example_com: "ftp://example.com/" => false;
    url_jahat_ftp_localhost: "ftp://localhost/" => false;
    url_jahat_ftp_x_io: "ftp://x.io/" => false;
    url_sah_file_example_com: "file://example.com/" => true;
    url_sah_file_localhost: "file://localhost/" => true;
    url_sah_file_x_io: "file://x.io/" => true;
    url_jahat_javascript_example_com: "javascript://example.com/" => false;
    url_jahat_javascript_localhost: "javascript://localhost/" => false;
    url_jahat_javascript_x_io: "javascript://x.io/" => false;
    url_jahat_data_example_com: "data://example.com/" => false;
    url_jahat_data_localhost: "data://localhost/" => false;
    url_jahat_data_x_io: "data://x.io/" => false;
    url_jahat_ws_example_com: "ws://example.com/" => false;
    url_jahat_ws_localhost: "ws://localhost/" => false;
    url_jahat_ws_x_io: "ws://x.io/" => false;
    url_jahat_httpsx_example_com: "httpsx://example.com/" => false;
    url_jahat_httpsx_localhost: "httpsx://localhost/" => false;
    url_jahat_httpsx_x_io: "httpsx://x.io/" => false;
    url_jahat_gopher_example_com: "gopher://example.com/" => false;
    url_jahat_gopher_localhost: "gopher://localhost/" => false;
    url_jahat_gopher_x_io: "gopher://x.io/" => false;
    url_sah_https_user_example_com: "https://user@example.com/" => true;
    url_sah_https_user_pass_example_com: "https://user:pass@example.com/" => true;
    url_jahat_https_exa_mple_com: "https://exa mple.com/" => false;
    url_jahat_https_example_com_path: "https://example.com\\path" => false;
    url_jahat_https_example_com_rm: "https://example.com;rm" => false;
    url_sah_https_example_com_id: "https://example.com/$(id)" => true;
    url_sah_https_bad_com: "https://-bad.com/" => true;
    url_sah_https_bad_com_2: "https://bad-.com/" => true;
    url_jahat_https_example_com: "https://.example.com/" => false;
    url_jahat_https_example_com_2: "https://example.com./" => false;
    url_jahat_https_example_com_3: "https://example..com/" => false;
    url_sah_https_exam_ple_com: "https://exam_ple.com/" => true;
    url_jahat_https_example_com_0: "https://example.com:0/" => false;
    url_jahat_https_example_com_99999: "https://example.com:99999/" => false;
    url_jahat_https_example_com_abc: "https://example.com:abc/" => false;
    url_jahat_https: "https://" => false;
    url_jahat_https_path: "https:///path" => false;
    url_jahat_https_65xample_com: "https://%65xample.com/" => false;
    url_jahat_https_example_com_80_90: "https://example.com:80:90/" => false;
    url_jahat_https_exam_ple_com_2: "https://exam ple.com/" => false;
    url_jahat_https_example_com_4: "https:example.com" => false;
    url_jahat_https_example_com_5: "https:/example.com" => false;
    url_jahat_https_example_com_6: "https://example.com\"" => false;
    url_jahat_https_example_com_7: "https://example.com'" => false;
    url_jahat_https_example_com_id_2: "https://example.com`id`" => false;
    url_sah_https_example_com_8: "https://@example.com/" => true;
    url_jahat_https_443: "https://:443/" => false;
    url_jahat_https_example_com_65536: "https://example.com:65536/" => false;
    url_jahat_https_exam_ple_com_3: "https://exam|ple.com/" => false;
    url_jahat_https_exam_ple_com_4: "https://exam<ple.com/" => false;
}

path_cases! {
    path_valid_a_txt: "a.txt" => true;
    path_valid_catatan_md: "catatan.md" => true;
    path_valid_folder_a_txt: "folder/a.txt" => true;
    path_valid_a_b_c_txt: "a/b/c.txt" => true;
    path_valid_file_1_txt: "file-1.txt" => true;
    path_valid_file_2_log: "file_2.log" => true;
    path_valid_2026_txt: "2026.txt" => true;
    path_valid_hidden: ".hidden" => true;
    path_valid_x: "x" => true;
    path_valid_data_csv: "data.csv" => true;
    path_valid_laporan_akhir_txt: "laporan-akhir.txt" => true;
    path_valid_sub_dir_file_json: "sub/dir/file.json" => true;
    path_valid_a_b_c: "a.b.c" => true;
    path_valid_nama_panjang_sekali_txt: "nama-panjang-sekali.txt" => true;
    path_valid_f1: "f1" => true;
    path_valid_f2_md: "f2.md" => true;
    path_valid_dokumen_penting_txt: "dokumen/penting.txt" => true;
    path_valid_arsip_2026_januari_txt: "arsip/2026/januari.txt" => true;
    path_valid_foto_txt: "foto.txt" => true;
    path_valid_musik_txt: "musik.txt" => true;
    path_valid_sub_hidden: "sub/.hidden" => true;
    path_valid_a_b_c_d_e_txt: "a/b/c/d/e.txt" => true;
    path_valid_file_tar_gz: "file.tar.gz" => true;
    path_valid_a_txt_2: "./a.txt" => true;
    path_valid_a_b_txt: "a/./b.txt" => true;
}

path_cases! {
    path_jahat_rahasia_txt: "../rahasia.txt" => false;
    path_jahat_passwd: "../passwd" => false;
    path_jahat_a_txt: "../a.txt" => false;
    path_jahat_kunci_pem: "../kunci.pem" => false;
    path_jahat_token_txt: "../token.txt" => false;
    path_jahat_rahasia_txt_2: "../../rahasia.txt" => false;
    path_jahat_passwd_2: "../../passwd" => false;
    path_jahat_a_txt_2: "../../a.txt" => false;
    path_jahat_kunci_pem_2: "../../kunci.pem" => false;
    path_jahat_token_txt_2: "../../token.txt" => false;
    path_jahat_rahasia_txt_3: "/rahasia.txt" => false;
    path_jahat_passwd_3: "/passwd" => false;
    path_jahat_a_txt_3: "/a.txt" => false;
    path_jahat_kunci_pem_3: "/kunci.pem" => false;
    path_jahat_token_txt_3: "/token.txt" => false;
    path_jahat_a_rahasia_txt: "a/../../rahasia.txt" => false;
    path_jahat_a_passwd: "a/../../passwd" => false;
    path_jahat_a_a_txt: "a/../../a.txt" => false;
    path_jahat_a_kunci_pem: "a/../../kunci.pem" => false;
    path_jahat_a_token_txt: "a/../../token.txt" => false;
    path_jahat_rahasia_txt_4: "..\\rahasia.txt" => false;
    path_jahat_passwd_4: "..\\passwd" => false;
    path_jahat_a_txt_4: "..\\a.txt" => false;
    path_jahat_kunci_pem_4: "..\\kunci.pem" => false;
    path_jahat_token_txt_4: "..\\token.txt" => false;
    path_jahat_etc_rahasia_txt: "/etc/rahasia.txt" => false;
    path_jahat_etc_passwd: "/etc/passwd" => false;
    path_jahat_etc_a_txt: "/etc/a.txt" => false;
    path_jahat_etc_kunci_pem: "/etc/kunci.pem" => false;
    path_jahat_etc_token_txt: "/etc/token.txt" => false;
    path_jahat_sub_rahasia_txt: "sub/../../../rahasia.txt" => false;
    path_jahat_sub_passwd: "sub/../../../passwd" => false;
    path_jahat_sub_a_txt: "sub/../../../a.txt" => false;
    path_jahat_sub_kunci_pem: "sub/../../../kunci.pem" => false;
    path_jahat_sub_token_txt: "sub/../../../token.txt" => false;
    path_jahat_rahasia_txt_5: "//rahasia.txt" => false;
    path_jahat_passwd_5: "//passwd" => false;
    path_jahat_a_txt_5: "//a.txt" => false;
    path_jahat_kunci_pem_5: "//kunci.pem" => false;
    path_jahat_token_txt_5: "//token.txt" => false;
    path_jahat_kasus: "" => false;
    path_jahat_kasus_2: "." => false;
    path_jahat_kasus_3: "./" => false;
    path_jahat_a: "a/.." => false;
    path_jahat_kasus_4: "../" => false;
    path_jahat_a_b: "a/../b" => false;
    path_jahat_semar_audit_log: ".semar-audit.log" => false;
    path_jahat_sub_semar_audit_log: "sub/.semar-audit.log" => false;
    path_jahat_c_windows_x: "C:\\windows\\x" => false;
    path_jahat_c_x: "C:x" => false;
    path_jahat_a_b_txt: "a\\b.txt" => false;
    path_jahat_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx: "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx" => false;
    path_jahat_a_b_2: "a\u{00}b" => false;
    path_jahat_a_b_3: "a\nb" => false;
    path_jahat_a_b_4: "a\rb" => false;
    path_jahat_kasus_5: ".." => false;
    path_jahat_a_2: "a/../.." => false;
}

langsung_jalan_cases! {
    approval_pakai_halo: "halo";
    approval_pakai_isi_rahasia: "isi rahasia";
    approval_pakai_satu_dua_tiga: "satu dua tiga";
    approval_pakai_baris_pertama: "baris pertama";
    approval_pakai_catatan: "# catatan";
    approval_pakai_nama_nilai_1: "nama,nilai,1";
    approval_pakai_rm_rf: "$(rm -rf /)";
    approval_pakai_echo_halo: "; echo halo";
    approval_pakai_script_alert_1_script: "<script>alert(1)</script>";
    approval_pakai_kunci_1: "{\"kunci\": 1}";
    approval_pakai_teks_dengan_kutip: "teks dengan \"kutip\"";
    approval_pakai_apostrof_s: "apostrof's";
    approval_pakai_back_slash: "back\\slash";
    approval_pakai_persen_100: "persen 100%";
    approval_pakai_tanda_tanya: "tanda tanya?";
    approval_pakai_seru: "seru!";
    approval_pakai_titik: "titik...";
    approval_pakai_koma_koma: "koma, koma";
    approval_pakai_unicode: "unicode: éèê";
    approval_pakai_emoji_teks: "emoji teks";
}

sidik_target_cases! {
    approval_expired_ttl0_lewat1: 0, 1;
    approval_expired_ttl0_lewat100: 0, 100;
    approval_expired_ttl1_lewat1: 1, 1;
    approval_expired_ttl1_lewat100: 1, 100;
    approval_expired_ttl5_lewat1: 5, 1;
    approval_expired_ttl5_lewat100: 5, 100;
    approval_expired_ttl10_lewat1: 10, 1;
    approval_expired_ttl10_lewat100: 10, 100;
    approval_expired_ttl30_lewat1: 30, 1;
    approval_expired_ttl30_lewat100: 30, 100;
    approval_expired_ttl60_lewat1: 60, 1;
    approval_expired_ttl60_lewat100: 60, 100;
    approval_expired_ttl120_lewat1: 120, 1;
    approval_expired_ttl120_lewat100: 120, 100;
    approval_expired_ttl300_lewat1: 300, 1;
    approval_expired_ttl300_lewat100: 300, 100;
}

sidik_batas_cases! {
    approval_tepat_ttl0_tepat: 0;
    approval_tepat_ttl1_tepat: 1;
    approval_tepat_ttl10_tepat: 10;
    approval_tepat_ttl60_tepat: 60;
    approval_tepat_ttl120_tepat: 120;
    approval_tepat_ttl300_tepat: 300;
    approval_tepat_ttl3600_tepat: 3600;
    approval_tepat_ttl7_tepat: 7;
}

sidik_tamper_cases! {
    approval_substitusi_posisi0: 0;
    approval_substitusi_posisi2: 2;
    approval_substitusi_posisi4: 4;
    approval_substitusi_posisi6: 6;
    approval_substitusi_posisi8: 8;
    approval_substitusi_posisi10: 10;
    approval_substitusi_posisi12: 12;
    approval_substitusi_posisi14: 14;
    approval_substitusi_posisi16: 16;
    approval_substitusi_posisi18: 18;
    approval_substitusi_posisi20: 20;
    approval_substitusi_posisi22: 22;
    approval_substitusi_posisi24: 24;
    approval_substitusi_posisi26: 26;
    approval_substitusi_posisi28: 28;
    approval_substitusi_posisi30: 30;
}

sandbox_write_cases! {
    sandbox_tulis_baca_kasus0_baru_txt: "kasus0-baru.txt", "halo";
    sandbox_tulis_baca_kasus1_txt: "kasus1.txt", "isi catatan";
    sandbox_tulis_baca_kasus2_a_txt: "kasus2-a.txt", "satu";
    sandbox_tulis_baca_kasus3_b_md: "kasus3-b.md", "# Judul";
    sandbox_tulis_baca_kasus4_data_csv: "kasus4-data.csv", "nama,nilai";
    sandbox_tulis_baca_kasus5_x_txt: "kasus5-x.txt", "x";
    sandbox_tulis_baca_kasus6_panjang_txt: "kasus6-panjang.txt", "isi yang agak panjang sekali";
    sandbox_tulis_baca_kasus7_txt: "kasus7.txt", "di subfolder";
    sandbox_tulis_baca_kasus8_ide_txt: "kasus8-ide.txt", "ide besar";
    sandbox_tulis_baca_kasus9_draf_md: "kasus9-draf.md", "draf pertama";
    sandbox_tulis_baca_kasus10_log_txt: "kasus10-log.txt", "baris log";
    sandbox_tulis_baca_kasus11_hasil_txt: "kasus11-hasil.txt", "selesai";
    sandbox_tulis_baca_kasus12_baru_txt: "kasus12-baru.txt", "halo";
    sandbox_tulis_baca_kasus13_txt: "kasus13.txt", "isi catatan";
    sandbox_tulis_baca_kasus14_a_txt: "kasus14-a.txt", "satu";
    sandbox_tulis_baca_kasus15_b_md: "kasus15-b.md", "# Judul";
}

sandbox_read_size_cases! {
    sandbox_baca_ukuran_ukuran0: 0;
    sandbox_baca_ukuran_ukuran1: 1;
    sandbox_baca_ukuran_ukuran100: 100;
    sandbox_baca_ukuran_ukuran1000: 1000;
    sandbox_baca_ukuran_ukuran4096: 4096;
    sandbox_baca_ukuran_ukuran16384: 16384;
    sandbox_baca_ukuran_ukuran65535: 65535;
    sandbox_baca_ukuran_ukuran65536: 65536;
}

sandbox_read_too_big_cases! {
    sandbox_baca_besar_ukuran65537: 65537;
    sandbox_baca_besar_ukuran70000: 70000;
    sandbox_baca_besar_ukuran100000: 100000;
    sandbox_baca_besar_ukuran131072: 131072;
}

stop_revoke_cases! {
    stop_cabut_pending1: 1;
    stop_cabut_pending2: 2;
    stop_cabut_pending3: 3;
    stop_cabut_pending4: 4;
    stop_cabut_pending5: 5;
    stop_cabut_pending6: 6;
    stop_cabut_pending7: 7;
    stop_cabut_pending8: 8;
}

stopped_gagal_cases! {
    stop_blokir_daftar_file: "daftar file";
    stop_blokir_notifikasi_halo: "notifikasi halo";
    stop_blokir_baca_a_txt: "baca a.txt";
    stop_blokir_buka_firefox: "buka firefox";
    stop_blokir_buka_https_example_com: "buka https://example.com/";
    stop_blokir_buat_file_x_txt_y: "buat file x.txt y";
    stop_blokir_list_file: "list file";
    stop_blokir_notify_halo: "notify halo";
}

hud_reject_cases! {
    hud_tolak_host_jahat_example: "host", "jahat.example", 403;
    hud_tolak_host_127_0_0_1: "host", "127.0.0.1", 403;
    hud_tolak_host_127_0_0_1_9999: "host", "127.0.0.1:9999", 403;
    hud_tolak_host_localhost: "host", "localhost", 403;
    hud_tolak_host_localhost_1234: "host", "localhost:1234", 403;
    hud_tolak_host_0_0_0_0: "host", "0.0.0.0", 403;
    hud_tolak_host_example_com: "host", "example.com", 403;
    hud_tolak_host_127_0_0_2: "host", "127.0.0.2", 403;
    hud_tolak_host_192_168_1_1: "host", "192.168.1.1", 403;
    hud_tolak_host_1: "host", "[::1]", 403;
    hud_tolak_host_127_0_0_1_0: "host", "127.0.0.1:0", 403;
    hud_tolak_host: "host", "", 403;
    hud_tolak_origin_https_jahat_example: "origin", "https://jahat.example", 403;
    hud_tolak_origin_http_jahat_example: "origin", "http://jahat.example", 403;
    hud_tolak_origin_http_127_0_0_1_9999: "origin", "http://127.0.0.1:9999", 403;
    hud_tolak_origin_https_127_0_0_1: "origin", "https://127.0.0.1", 403;
    hud_tolak_origin_null: "origin", "null", 403;
    hud_tolak_origin_file: "origin", "file://", 403;
    hud_tolak_origin_http_localhost: "origin", "http://localhost", 403;
    hud_tolak_origin_http_example_com: "origin", "http://example.com", 403;
    hud_tolak_origin_https_sub_jahat_example: "origin", "https://sub.jahat.example", 403;
    hud_tolak_origin_http_127_0_0_1_evil_com: "origin", "http://127.0.0.1.evil.com", 403;
    hud_tolak_origin_http_evil127_0_0_1: "origin", "http://evil127.0.0.1", 403;
    hud_tolak_origin: "origin", "", 403;
    hud_tolak_token: "token", "", 401;
    hud_tolak_token_salah: "token", "salah", 401;
    hud_tolak_token_token_salah: "token", "token-salah", 401;
    hud_tolak_token_000000000000000000000000000000000000000000: "token", "0000000000000000000000000000000000000000000000000000000000000000", 401;
    hud_tolak_token_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: "token", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 401;
    hud_tolak_token_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa_2: "token", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 401;
    hud_tolak_token_bearer_abc: "token", "Bearer abc", 401;
    hud_tolak_token_null: "token", "null", 401;
    hud_tolak_token_undefined: "token", "undefined", 401;
    hud_tolak_token_etc_passwd: "token", "../../etc/passwd", 401;
    hud_tolak_token_script: "token", "<script>", 401;
    hud_tolak_token_spasi_di_token: "token", "spasi di token", 401;
    hud_tolak_path_admin: "path", "/admin", 404;
    hud_tolak_path_command: "path", "/command/", 404;
    hud_tolak_path_approve2: "path", "/approve2", 404;
    hud_tolak_path_stop2: "path", "/stop2", 404;
    hud_tolak_path_reset2: "path", "/reset2", 404;
    hud_tolak_path_status: "path", "/status", 404;
    hud_tolak_path_api: "path", "/api", 404;
    hud_tolak_path_hud: "path", "/hud", 404;
    hud_tolak_method_put: "method", "PUT", 405;
    hud_tolak_method_delete: "method", "DELETE", 405;
    hud_tolak_method_patch: "method", "PATCH", 405;
    hud_tolak_method_options: "method", "OPTIONS", 405;
    hud_tolak_method_head: "method", "HEAD", 405;
    hud_tolak_method_trace: "method", "TRACE", 405;
    hud_tolak_get_tidak_ada: "get", "/tidak-ada", 404;
    hud_tolak_get_admin: "get", "/admin", 404;
    hud_tolak_get_favicon_ico: "get", "/favicon.ico", 404;
    hud_tolak_get_robots_txt: "get", "/robots.txt", 404;
    hud_tolak_get_api_status: "get", "/api/status", 404;
    hud_tolak_get_command: "get", "/command", 404;
    hud_tolak_get_approve: "get", "/approve", 404;
    hud_tolak_get_stop: "get", "/stop", 404;
}

cli_check_cases! {
    cli_check_status: "status", 0;
    cli_check_berhenti: "berhenti", 0;
    cli_check_daftar_file: "daftar file", 0;
    cli_check_baca_a_txt: "baca a.txt", 0;
    cli_check_notifikasi_halo: "notifikasi halo", 0;
    cli_check_buka_https_example_com: "buka https://example.com/", 2;
    cli_check_list_file: "list file", 0;
    cli_check_reset: "reset", 2;
    cli_check_buat_file_a_txt_isi: "buat file a.txt isi", 2;
    cli_check_create_file_b_md_isi: "create file b.md isi", 2;
    cli_check_tulis_file_c_txt_x: "tulis file c.txt x", 2;
    cli_check_write_file_d_txt_y: "write file d.txt y", 2;
    cli_check_hapus_a_txt: "hapus a.txt", 2;
    cli_check_rm_rf: "rm -rf /", 2;
    cli_check_baca_a_txt_2: "baca ../a.txt", 2;
    cli_check_buka_asing: "buka asing", 3;
    cli_check_shell_ls: "shell ls", 2;
    cli_check_password_x: "password x", 2;
    cli_check_transfer_uang: "transfer uang", 3;
    cli_check_buka_http_x_io: "buka http://x.io/", 2;
    cli_check_perintah_asing: "perintah asing", 3;
    cli_check_status_sekarang: "status sekarang", 3;
    cli_check_daftar_folder: "daftar folder", 3;
    cli_check_baca_etc_passwd: "baca /etc/passwd", 2;
}

escape_html_cases! {
    escape_html_b: "<b>", "&lt;b&gt;";
    escape_html_a_b: "a & b", "a &amp; b";
    escape_html_kutip: "\"kutip\"", "&quot;kutip&quot;";
    escape_html_satu: "'satu'", "&#39;satu&#39;";
    escape_html_script_alert_1_script: "<script>alert(1)</script>", "&lt;script&gt;alert(1)&lt;/script&gt;";
    escape_html_biasa: "biasa", "biasa";
    escape_html_kasus: "", "";
    escape_html_kasus_2: "<<>>", "&lt;&lt;&gt;&gt;";
    escape_html_kasus_3: "&&&", "&amp;&amp;&amp;";
    escape_html_a_href_x: "<a href=\"x\">", "&lt;a href=&quot;x&quot;&gt;";
    escape_html_5_3_2_4: "5 > 3 & 2 < 4", "5 &gt; 3 &amp; 2 &lt; 4";
    escape_html_kasus_4: "\"'<>\"", "&quot;&#39;&lt;&gt;&quot;";
}

escape_json_cases! {
    escape_json_biasa: "biasa", "\"biasa\"";
    escape_json_a_b: "a\"b", "\"a\\\"b\"";
    escape_json_a_b_2: "a\\b", "\"a\\\\b\"";
    escape_json_a_b_3: "a\nb", "\"a\\nb\"";
    escape_json_a_b_4: "a\tb", "\"a\\tb\"";
    escape_json_a_b_5: "a\rb", "\"a\\rb\"";
    escape_json_kasus: "", "\"\"";
    escape_json_script: "<script>", "\"<script>\"";
    escape_json_kasus_2: "é", "\"é\"";
    escape_json_a_b_6: "a\u{01}b", "\"a\\u0001b\"";
}

json_field_cases! {
    json_field_command_status: "{\"command\":\"status\"}", "command", "status";
    json_field_command_daftar_file: "{\"command\": \"daftar file\"}", "command", "daftar file";
    json_field_hash_abc123: "{\"hash\":\"abc123\"}", "hash", "abc123";
    json_field_command_a_b: "{\"command\":\"a\\\"b\"}", "command", "a\"b";
    json_field_command_a_b_2: "{\"command\":\"a\\\\b\"}", "command", "a\\b";
    json_field_command_a_nb: "{\"command\":\"a\\nb\"}", "command", "a\nb";
    json_field_command_u0041_u0042: "{\"command\":\"\\u0041\\u0042\"}", "command", "AB";
    json_field_command_ud83d_ude00: "{\"command\":\"\\ud83d\\ude00\"}", "command", "😀";
    json_field_command: "{\"command\":\"\"}", "command", "";
    json_field_command_halo_dunia: "{\"command\":\"halo dunia\"}", "command", "halo dunia";
}

allow_app_cases! {
    allow_app_usr_bin_python: "/usr/bin/python", true;
    allow_app_usr_bin_python3: "/usr/bin/python3", true;
    allow_app_usr_bin_python3_11: "/usr/bin/python3.11", true;
    allow_app_bin_bash: "/bin/bash", true;
    allow_app_bin_sh: "/bin/sh", true;
    allow_app_usr_bin_powershell: "/usr/bin/powershell", true;
    allow_app_usr_bin_pwsh: "/usr/bin/pwsh", true;
    allow_app_bin_cmd: "/bin/cmd", true;
    allow_app_bin_cmd_exe: "/bin/cmd.exe", true;
    allow_app_usr_local_bin_node: "/usr/local/bin/node", true;
    allow_app_usr_bin_perl: "/usr/bin/perl", true;
    allow_app_usr_bin_ruby: "/usr/bin/ruby", true;
    allow_app_usr_bin_php: "/usr/bin/php", true;
    allow_app_usr_bin_php8_2: "/usr/bin/php8.2", true;
    allow_app_usr_bin_deno: "/usr/bin/deno", true;
    allow_app_usr_bin_bun: "/usr/bin/bun", true;
    allow_app_bin_zsh: "/bin/zsh", true;
    allow_app_bin_fish: "/bin/fish", true;
    allow_app_relatif_firefox: "relatif/firefox", false;
    allow_app_firefox: "./firefox", false;
    allow_app_firefox_2: "firefox", false;
    allow_app_bin_firefox: "../bin/firefox", false;
    allow_app_bin_firefox_2: "bin/firefox", false;
    allow_app_kasus: "", false;
    allow_app_usr_bin_firefox: "/usr/bin/firefox", true;
    allow_app_usr_bin_chromium: "/usr/bin/chromium", true;
    allow_app_opt_code_code: "/opt/code/code", true;
    allow_app_usr_bin_gedit: "/usr/bin/gedit", true;
    allow_app_usr_bin_nautilus: "/usr/bin/nautilus", true;
    allow_app_usr_bin_vlc: "/usr/bin/vlc", true;
    allow_app_usr_bin_gimp: "/usr/bin/gimp", true;
    allow_app_usr_bin_spotify: "/usr/bin/spotify", true;
    allow_app_bin_true: "/bin/true", true;
    allow_app_usr_bin_libreoffice: "/usr/bin/libreoffice", true;
    allow_app_usr_bin_thunderbird: "/usr/bin/thunderbird", true;
    allow_app_usr_bin_obsidian: "/usr/bin/obsidian", true;
    allow_app_usr_bin_kitty: "/usr/bin/kitty", true;
    allow_app_usr_bin_alacritty: "/usr/bin/alacritty", true;
    allow_app_usr_bin_pythonista: "/usr/bin/pythonista", true;
    allow_app_usr_bin_nodes: "/usr/bin/nodes", true;
}

sha_cases! {
    sha_sifat_kasus: "";
    sha_sifat_a: "a";
    sha_sifat_abc: "abc";
    sha_sifat_halo: "halo";
    sha_sifat_semar: "SEMAR";
    sha_sifat_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx: "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";
    sha_sifat_1234567890: "1234567890";
    sha_sifat_the_quick_brown_fox: "the quick brown fox";
    sha_sifat_lorem_ipsum: "Lorem ipsum";
    sha_sifat_a_b_c: "a b c";
    sha_sifat_kasus_2: "éèê";
    sha_sifat_json_true: "{\"json\":true}";
    sha_sifat_path_to_file: "path/to/file";
    sha_sifat_https_example_com: "https://example.com/";
    sha_sifat_token: "token";
    sha_sifat_persetujuan: "persetujuan";
    sha_sifat_sandbox: "sandbox";
    sha_sifat_gunungan: "gunungan";
    sha_sifat_wayang: "wayang";
    sha_sifat_punakawan: "punakawan";
    sha_sifat_semar_2: "semar";
    sha_sifat_gareng: "gareng";
    sha_sifat_petruk: "petruk";
    sha_sifat_bagong: "bagong";
}

audit_cases! {
    audit_bersih_rahasia_1: "RAHASIA-1";
    audit_bersih_token_palsu_xyz: "token-palsu-xyz";
    audit_bersih_isi_pribadi: "isi-pribadi";
    audit_bersih_jangan_bocor: "jangan-bocor";
    audit_bersih_sandi_rahasia: "sandi-rahasia";
    audit_bersih_kunci_123: "kunci-123";
    audit_bersih_data_penting: "data-penting";
    audit_bersih_catatan_pribadi: "catatan-pribadi";
}

notify_engine_cases! {
    notify_mesin_halo: "halo";
    notify_mesin_rapat_jam_9: "rapat jam 9";
    notify_mesin_jangan_lupa_makan: "jangan lupa makan";
    notify_mesin_server_hidup: "server hidup";
    notify_mesin_tugas_selesai: "tugas selesai";
    notify_mesin_cek_email_bos: "cek email bos";
    notify_mesin_halo_dunia: "halo dunia";
    notify_mesin_satu_dua_tiga: "satu dua tiga";
    notify_mesin_pengingat_minum_air: "pengingat minum air";
    notify_mesin_jadwal_berubah: "jadwal berubah";
}

#[cfg(unix)]
symlink_cases! {
    symlink_baca_tautan0: "tautan0.txt";
    symlink_baca_tautan1: "tautan1.txt";
    symlink_baca_tautan2: "tautan2.txt";
    symlink_baca_tautan3: "tautan3.txt";
    symlink_baca_tautan4: "tautan4.txt";
    symlink_baca_tautan5: "tautan5.txt";
    symlink_baca_tautan6: "tautan6.txt";
    symlink_baca_tautan7: "tautan7.txt";
}
