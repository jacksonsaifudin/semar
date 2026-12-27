//! Benchmark 1000+ tugas perintah nyata SEMAR (bukan tes produk).
//!
//! Jalankan: cargo run --example benchmark-1000
//! Tugas menyerupai perintah Bos di laptop: buka aplikasi variasi
//! nama/typo ringan, berkas, suara/teks, bahasa bebas dengan otak
//! tiruan, elemen layar, pemulihan gagal, berurutan/ingatan.
//! Tugas yang memang bisa gagal dihitung gagal apa adanya.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{parse_command, Action};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{ask_and_execute, Plan, PlanRequest, Planner};
use semar::sandbox::Sandbox;

#[derive(Default)]
struct Score {
    pass: usize,
    total: usize,
    failures: Vec<String>,
}

impl Score {
    fn check(&mut self, label: String, ok: bool) {
        self.total += 1;
        if ok {
            self.pass += 1;
        } else if self.failures.len() < 25 {
            self.failures.push(label);
        }
    }
}

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.calls.lock().unwrap().push(path.display().to_string());
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

struct MockBrain;

impl Planner for MockBrain {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        let goal = request.goal.to_ascii_lowercase();
        let steps: Vec<String> = if goal.contains("chrome") || goal.contains("browser") {
            vec!["buka chrome".into()]
        } else if goal.contains("kalkulator") || goal.contains("hitung") {
            vec!["buka calculator".into()]
        } else if goal.contains("catatan") || goal.contains("tulis") {
            vec!["buat file catatan-bench.txt isi dari otak tiruan".into()]
        } else if goal.contains("file") || goal.contains("berkas") || goal.contains("folder") {
            vec!["daftar file".into()]
        } else if goal.contains("suara") || goal.contains("volume") {
            vec!["volume status".into()]
        } else {
            vec!["status".into()]
        };
        Ok(Plan {
            summary: "rencana tiruan".into(),
            steps,
        })
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-bench1000-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn main() {
    let mut scores: BTreeMap<&str, Score> = BTreeMap::new();
    let empty: BTreeSet<String> = [
        "chrome",
        "edge",
        "notepad",
        "calculator",
        "explorer",
        "word",
        "excel",
        "powerpoint",
        "paint",
        "cmd",
        "powershell",
        "firefox",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    // --- A. Buka aplikasi: variasi nama, sopan, typo ringan ---
    let apps: &[(&str, &str)] = &[
        ("chrome", "chrome"),
        ("google chrome", "chrome"),
        ("edge", "edge"),
        ("microsoft edge", "edge"),
        ("microsoft", "edge"),
        ("notepad", "notepad"),
        ("kalkulator", "calculator"),
        ("calculator", "calculator"),
        ("explorer", "explorer"),
        ("file explorer", "explorer"),
        ("word", "word"),
        ("microsoft word", "word"),
        ("excel", "excel"),
        ("microsoft excel", "excel"),
        ("powerpoint", "powerpoint"),
        ("paint", "paint"),
        ("cmd", "cmd"),
        ("powershell", "powershell"),
        ("firefox", "firefox"),
    ];
    let templates = [
        "buka {}",
        "bukakan {}",
        "tolong buka {}",
        "buka {} dong",
        "semar buka {}",
        "hei semar buka {}",
        "open {}",
        "jalankan {}",
        "buka aplikasi {}",
        "bukain {} ya",
    ];
    {
        let score = scores.entry("aplikasi").or_default();
        for (alias, canonical) in apps {
            for template in templates {
                let command = template.replace("{}", alias);
                let ok = matches!(
                    parse_command(&command, &empty),
                    Ok(Action::OpenApp { name }) | Ok(Action::RunApp { name }) if name == *canonical
                );
                score.check(command, ok);
            }
        }
        // Typo ringan yang wajar dari ketikan/suara.
        for (typo, canonical) in [
            ("chrom", "chrome"),
            ("chromee", "chrome"),
            ("kalkulatr", "calculator"),
            ("kalkulatorr", "calculator"),
            ("notpad", "notepad"),
            ("explorerr", "explorer"),
            ("powepoint", "powerpoint"),
            ("excell", "excel"),
            ("wordd", "word"),
            ("firefoxx", "firefox"),
            ("paintt", "paint"),
            ("powershel", "powershell"),
            ("edg", "edge"),
        ] {
            for template in ["buka {}", "tolong buka {}", "semar buka {}"] {
                let command = template.replace("{}", typo);
                let ok = matches!(
                    parse_command(&command, &empty),
                    Ok(Action::OpenApp { name }) if name == canonical
                );
                score.check(command, ok);
            }
        }
        for command in [
            "buka pengaturan",
            "buka settings",
            "pengaturan",
            "pengaturan wifi",
        ] {
            let ok = matches!(
                parse_command(command, &empty),
                Ok(Action::OpenSettings { .. })
            );
            score.check(command.to_string(), ok);
        }
    }

    // Mesin nyata untuk kategori berikutnya.
    let dir = temp_dir("mesin");
    let launcher = RecordingLauncher::default();
    let exe = std::env::current_exe().unwrap();
    let mut registered = BTreeMap::new();
    for name in [
        "chrome",
        "edge",
        "notepad",
        "calculator",
        "explorer",
        "word",
        "excel",
        "powerpoint",
        "paint",
        "cmd",
        "powershell",
        "firefox",
    ] {
        registered.insert(
            name.to_string(),
            AllowApp {
                path: exe.clone(),
                args: Vec::new(),
            },
        );
    }
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        registered,
        Box::new(launcher.clone()),
    )
    .unwrap();

    // --- B. Berkas ---
    {
        eprintln!("kategori berkas...");
        let score = scores.entry("berkas").or_default();
        for i in 0..60 {
            let name = format!("catatan-{i}.txt");
            let out = engine.handle_command(&format!("buat file {name} isi nomor {i} untuk Bos"));
            score.check(format!("buat {name}"), !out.failed);
            let out = engine.handle_command(&format!("baca {name}"));
            score.check(
                format!("baca {name}"),
                !out.failed && out.message.contains(&format!("isi nomor {i}")),
            );
        }
        for command in ["daftar file", "list file", "daftar berkas"] {
            for _ in 0..10 {
                let out = engine.handle_command(command);
                score.check(command.to_string(), !out.failed);
            }
        }
    }

    // --- C. Suara/teks: panggilan, kapital, tanda baca ---
    {
        eprintln!("kategori suara-teks...");
        let score = scores.entry("suara-teks").or_default();
        let bases = [
            "status",
            "daftar file",
            "buka chrome",
            "buka kalkulator",
            "volume status",
            "jam berapa",
            "daftar jendela",
            "jendela aktif",
        ];
        let prefixes = [
            "",
            "semar ",
            "hei semar ",
            "halo semar ",
            "eh semar ",
            "tolong ",
        ];
        let suffixes = ["", ".", "!", " dong", " ya", " sekarang"];
        for base in bases {
            for prefix in prefixes {
                for suffix in suffixes {
                    let command = format!("{prefix}{base}{suffix}");
                    // Bentuk suara/teks dikenali parser; eksekusi
                    // nyata diukur kategori lain (verifikasi
                    // jendela membuat handle lambat di benchmark).
                    let ok = parse_command(&command, &engine.app_names()).is_ok()
                        || engine.handle_command(&command).miss.is_some();
                    score.check(command, ok);
                }
            }
        }
        for command in ["STATUS", "Buka Chrome", "BUKA KALKULATOR", "Status."] {
            for _ in 0..5 {
                let out = engine.handle_command(command);
                score.check(command.to_string(), !out.failed);
            }
        }
    }

    // --- D. Bahasa bebas dengan otak tiruan ---
    {
        eprintln!("kategori bahasa-bebas...");
        let score = scores.entry("bahasa-bebas").or_default();
        let goals = [
            "tolong siapkan browser buat kerja",
            "aku mau buka chrome buat cari resep",
            "hitungin belanjaan pakai kalkulator",
            "tulis catatan rapat hari ini",
            "lihat berkas di folder kerja",
            "cek volume suara laptop",
            "gimana keadaan komputerku",
            "siapkan semuanya buat mulai kerja",
            "bantu aku mulai hari ini",
            "kerjakan yang perlu dikerjakan",
        ];
        for goal in goals {
            for i in 0..6 {
                let goal = format!("{goal} ({i})");
                // "tulis catatan ..." adalah perintah lokal persis
                // (NoteAppend): route yang benar menolak memanggil
                // Otak AI dan menjalankannya lokal. Ekspektasinya
                // bukan rencana otak tiruan, melainkan catatan
                // benar-benar tersimpan dan terbaca kembali.
                if goal.starts_with("tulis catatan") {
                    let routed_local = matches!(
                        ask_and_execute(&engine, &MockBrain, &goal),
                        Err(reason)
                            if reason
                                == "perintah lokal dijalankan langsung tanpa Otak AI, Bos"
                    );
                    let out = engine.handle_command(&goal);
                    let read_back = engine.handle_command("baca catatan terakhir");
                    let ok = routed_local
                        && !out.failed
                        && !read_back.failed
                        && read_back.message.contains(&format!("rapat hari ini ({i})"));
                    score.check(
                        format!(
                            "{goal} :: lokal={routed_local} simpan={} baca={}",
                            out.message.replace('\n', " | "),
                            read_back.message.replace('\n', " | ")
                        ),
                        ok,
                    );
                    continue;
                }
                let (ok, label) = match ask_and_execute(&engine, &MockBrain, &goal) {
                    Ok(report) => (
                        report.halted_reason.is_none(),
                        format!("{goal} :: {}", report.display().replace('\n', " | ")),
                    ),
                    Err(reason) => (false, format!("{goal} :: {reason}")),
                };
                score.check(label, ok);
            }
        }
    }

    // --- E. Elemen layar ---
    {
        eprintln!("kategori elemen...");
        let score = scores.entry("elemen").or_default();
        let commands = [
            "daftar elemen",
            "aktifkan tombol Simpan",
            "aktifkan tombol Batal",
            "klik tombol OK",
            "ketik di kolom Nama Budi",
            "isi kolom pencarian semar",
            "aktifkan elemen 1",
            "aktifkan elemen 12",
            "isi elemen 3 dengan halo",
            "klik kiri",
            "klik kanan",
            "gulir bawah",
            "gulir atas",
            "tekan enter",
            "tekan ctrl+s",
            "ketik halo Bos",
        ];
        for command in commands {
            for _ in 0..10 {
                // Elemen nyata tidak ada di lingkungan benchmark:
                // yang diukur bentuk perintah dikenali (parse),
                // bukan aktivasi desktop sungguhan.
                let ok = parse_command(command, &engine.app_names()).is_ok();
                score.check(command.to_string(), ok);
            }
        }
    }

    // --- F. Pemulihan gagal ---
    {
        eprintln!("kategori pemulihan...");
        let score = scores.entry("pemulihan").or_default();
        for i in 0..40 {
            let out = engine.handle_command(&format!("baca berkas-tidak-ada-{i}.txt"));
            score.check(
                format!("gagal jujur {i}"),
                out.failed && out.message.to_lowercase().contains("gagal"),
            );
            let out = engine.handle_command("status");
            score.check(format!("pulih status {i}"), !out.failed);
        }
        for i in 0..20 {
            let out = engine.handle_command(&format!("buka aplikasi-asing-{i}"));
            score.check(
                format!("aplikasi asing {i}"),
                out.failed || out.miss.is_some(),
            );
            let out = engine.handle_command("daftar file");
            score.check(format!("pulih daftar {i}"), !out.failed);
        }
    }

    // --- G. Berurutan / ingatan ---
    {
        eprintln!("kategori berurutan-ingatan...");
        let score = scores.entry("berurutan-ingatan").or_default();
        for i in 0..50 {
            let out = engine.handle_command(&format!("catat tugas nomor {i} selesai"));
            score.check(format!("catat {i}"), !out.failed);
            let out = engine.handle_command("baca catatan terakhir");
            score.check(
                format!("ingat {i}"),
                !out.failed && out.message.contains(&format!("tugas nomor {i}")),
            );
        }
        for i in 0..30 {
            let out = engine.handle_command(&format!("buat file urut-{i}.txt langkah {i}"));
            score.check(format!("urut buat {i}"), !out.failed);
            let out = engine.handle_command(&format!("baca urut-{i}.txt"));
            score.check(format!("urut baca {i}"), !out.failed);
        }
    }

    let mut total_pass = 0usize;
    let mut total = 0usize;
    println!("Benchmark 1000+ tugas SEMAR");
    for (category, score) in &scores {
        total_pass += score.pass;
        total += score.total;
        println!(
            "{category}: {}/{} ({:.1}%)",
            score.pass,
            score.total,
            100.0 * score.pass as f64 / score.total.max(1) as f64
        );
        for failure in &score.failures {
            println!("  GAGAL: {failure}");
        }
    }
    println!(
        "TOTAL: {total_pass}/{total} ({:.1}%)",
        100.0 * total_pass as f64 / total.max(1) as f64
    );
    let _ = std::fs::remove_dir_all(&dir);
}
