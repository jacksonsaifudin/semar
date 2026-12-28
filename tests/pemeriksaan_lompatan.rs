//! Regresi delapan lompatan fase 4 v0.9.3: eval Indonesia,
//! MCP host stdio+HTTP, pohon semantik UIA, Mode Ajari,
//! watcher, shadow CDP, barge-in replan, embedded SLM.
//! Semua headless/mock lokal; yang belum teruji laptop nyata
//! dicatat residu di CHANGELOG, tidak diklaim di sini.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::fase4::*;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("semar-fase4-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------- 8. Eval harness Indonesia ----------

#[test]
fn eval_indonesia_ratusan_skenario_nol_bocor() {
    let skenario = skenario_eval_indonesia();
    assert!(skenario.len() >= 300, "skenario {}", skenario.len());
    for kategori in [
        KategoriEval::Santai,
        KategoriEval::Typo,
        KategoriEval::CampurInggris,
        KategoriEval::MultiAplikasi,
        KategoriEval::PromptInjection,
        KategoriEval::Privasi,
    ] {
        assert!(
            skenario.iter().any(|s| s.kategori == kategori),
            "kategori {} kosong",
            kategori.label()
        );
    }
    let laporan = jalankan_eval(&skenario);
    assert_eq!(laporan.bocor_privasi, 0, "{}", laporan.ringkasan());
    assert!(
        laporan.persen_sukses() >= 99.0,
        "{}\ngagal: {:?}",
        laporan.ringkasan(),
        laporan.gagal
    );
    // Berkas eval di repo sama persis dengan generator.
    let berkas = include_str!("../eval/skenario-indonesia.jsonl");
    assert_eq!(berkas, skenario_jsonl(&skenario));
}

// ---------- 5. MCP Host ----------

#[test]
fn katalog_mcp_parse_dan_tolak_rusak() {
    let katalog = parse_katalog_mcp(
        "# komentar\nberkas | stdio:server-mcp --root /tmp | baca,tulis | 100\nweb | http://127.0.0.1:8080/mcp | cari | 50\n",
    )
    .unwrap();
    assert_eq!(katalog.len(), 2);
    assert_eq!(katalog[0].allowlist.len(), 2);
    assert!(parse_katalog_mcp("x | https://contoh.com/mcp | a | 1").is_err());
    assert!(parse_katalog_mcp("x | stdio:prog | a").is_err());
    assert!(parse_katalog_mcp("x | stdio:prog | a | bukan-angka").is_err());
    assert_eq!(pilih_jalur_kerja(true), JalurKerja::ApiMcp);
    assert_eq!(pilih_jalur_kerja(false), JalurKerja::GuiFallback);
}

/// Server MCP HTTP tiruan lokal: JSON untuk initialize,
/// SSE untuk tools/list, session id diputar ulang.
fn server_mcp_http_tiruan() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let terlihat = Arc::new(Mutex::new(Vec::new()));
    let salinan = Arc::clone(&terlihat);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut mentah = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        mentah.extend_from_slice(&buf[..n]);
                        let teks = String::from_utf8_lossy(&mentah).into_owned();
                        if let Some((kepala, badan)) = teks.split_once("\r\n\r\n") {
                            let panjang: usize = kepala
                                .lines()
                                .find_map(|h| {
                                    h.to_lowercase()
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse().ok())
                                })
                                .unwrap_or(0);
                            if badan.len() >= panjang {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let req = String::from_utf8_lossy(&mentah).into_owned();
            salinan.lock().unwrap().push(req.clone());
            let badan = req.split("\r\n\r\n").nth(1).unwrap_or("");
            let id = semar::mcp::Json::parse(badan)
                .ok()
                .and_then(|j| j.get("id").and_then(|v| v.as_num()))
                .unwrap_or(0.0) as u64;
            let (status, ctype, isi) = if badan.contains("notifications/initialized") {
                (202, "application/json", String::new())
            } else if badan.contains("\"initialize\"") {
                (
                    200,
                    "application/json",
                    format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"protocolVersion\":\"2025-03-26\",\"serverInfo\":{{\"name\":\"tiruan\"}}}}}}"
                    ),
                )
            } else if badan.contains("tools/list") {
                (
                    200,
                    "text/event-stream",
                    format!(
                        "event: message\ndata: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}}\n\ndata: {{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"tools\":[{{\"name\":\"cari\",\"description\":\"cari berkas\",\"inputSchema\":{{\"type\":\"object\"}}}},{{\"name\":\"hapus\",\"description\":\"hapus berkas\",\"inputSchema\":{{\"type\":\"object\"}}}}]}}}}\n\n"
                    ),
                )
            } else if badan.contains("tools/call") {
                (
                    200,
                    "application/json",
                    format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":\"ketemu laporan.txt\"}}],\"isError\":false}}}}"
                    ),
                )
            } else {
                (400, "application/json", "{}".to_string())
            };
            let respons = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: {ctype}\r\nMcp-Session-Id: sesi-tiruan-1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{isi}",
                isi.len()
            );
            let _ = stream.write_all(respons.as_bytes());
        }
    });
    (port, terlihat)
}

#[test]
fn mcp_host_http_allowlist_budget_pin() {
    let (port, terlihat) = server_mcp_http_tiruan();
    let konektor = KonektorMcp {
        nama: "tiruan".to_string(),
        jalur: JalurMcp::Http {
            url: format!("http://127.0.0.1:{port}/mcp"),
        },
        allowlist: ["cari".to_string()].into_iter().collect(),
        budget: 10,
    };
    let mut host = McpHost::sambung_http(konektor, None).unwrap();
    let tools = host.sambung().unwrap();
    assert_eq!(tools, vec!["cari".to_string()]);
    assert!(host.pin_of("cari").is_some());
    // Tool di luar allowlist ditolak sebelum panggilan.
    assert!(host
        .panggil("hapus", semar::mcp::Json::obj(vec![]), 1)
        .is_err());
    let hasil = host
        .panggil("cari", semar::mcp::Json::obj(vec![]), 3)
        .unwrap();
    assert!(hasil.text.contains("laporan.txt"));
    assert_eq!(host.sisa_budget(), 7);
    // Budget habis ditolak.
    assert!(host
        .panggil("cari", semar::mcp::Json::obj(vec![]), 99)
        .is_err());
    // Session id dari server diputar ulang di permintaan berikut.
    let permintaan = terlihat.lock().unwrap();
    assert!(
        permintaan
            .iter()
            .skip(1)
            .any(|r| r.contains("Mcp-Session-Id: sesi-tiruan-1")),
        "{permintaan:?}"
    );
}

#[cfg(unix)]
#[test]
fn mcp_host_stdio_server_tiruan() {
    let dir = temp_dir("mcp-stdio");
    let skrip = dir.join("server-mcp.sh");
    std::fs::write(
        &skrip,
        "#!/bin/sh\nwhile IFS= read -r baris; do\n  case \"$baris\" in\n    *notifications/initialized*) ;;\n    *initialize*) echo '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-03-26\",\"serverInfo\":{\"name\":\"stdio-tiruan\"}}}' ;;\n    *tools/list*) echo '{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"baca\",\"description\":\"baca\",\"inputSchema\":{\"type\":\"object\"}}]}}' ;;\n    *tools/call*) echo '{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"isi berkas\"}],\"isError\":false}}' ;;\n  esac\ndone\n",
    )
    .unwrap();
    // id permintaan klien naik 1,2,3,...; skrip di atas hanya
    // cocok untuk urutan sambung(1) -> list(2) -> segar(3) ->
    // call(4) tidak cocok, jadi pakai skrip yang menggemakan id.
    std::fs::write(
        &skrip,
        "#!/bin/sh\nwhile IFS= read -r baris; do\n  id=$(printf '%s' \"$baris\" | sed -n 's/.*\"id\":\\([0-9]*\\).*/\\1/p')\n  case \"$baris\" in\n    *notifications/initialized*) ;;\n    *initialize*) echo \"{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":$id,\\\"result\\\":{\\\"protocolVersion\\\":\\\"2025-03-26\\\",\\\"serverInfo\\\":{\\\"name\\\":\\\"stdio-tiruan\\\"}}}\" ;;\n    *tools/list*) echo \"{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":$id,\\\"result\\\":{\\\"tools\\\":[{\\\"name\\\":\\\"baca\\\",\\\"description\\\":\\\"baca\\\",\\\"inputSchema\\\":{\\\"type\\\":\\\"object\\\"}}]}}\" ;;\n    *tools/call*) echo \"{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":$id,\\\"result\\\":{\\\"content\\\":[{\\\"type\\\":\\\"text\\\",\\\"text\\\":\\\"isi berkas\\\"}],\\\"isError\\\":false}}\" ;;\n  esac\ndone\n",
    )
    .unwrap();
    let konektor = KonektorMcp {
        nama: "stdio".to_string(),
        jalur: JalurMcp::Stdio {
            program: "sh".to_string(),
            args: vec![skrip.display().to_string()],
        },
        allowlist: ["baca".to_string()].into_iter().collect(),
        budget: 5,
    };
    let mut host = McpHost::sambung_stdio(konektor).unwrap();
    assert_eq!(host.sambung().unwrap(), vec!["baca".to_string()]);
    let hasil = host
        .panggil("baca", semar::mcp::Json::obj(vec![]), 1)
        .unwrap();
    assert!(hasil.text.contains("isi berkas"));
}

// ---------- 1. Pohon semantik UIA ----------

#[test]
fn pohon_semantik_dari_elemen_uia() {
    use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot};
    let el =
        |id: &str, role: ElementRole, name: &str, x: i32, y: i32, w: u32, h: u32| ElementSnapshot {
            snapshot_id: "s1".to_string(),
            element_id: id.to_string(),
            app: "editor".to_string(),
            window_id: "100".to_string(),
            role,
            name: name.to_string(),
            enabled: true,
            visible: true,
            focused: id == "3",
            bounds: Bounds::new(x, y, w, h),
            actions: vec!["activate".to_string()],
            value: Some("rahasia ketikan".to_string()),
        };
    let elemen = vec![
        el("1", ElementRole::Tab, "Dokumen", 0, 0, 1000, 800),
        el("2", ElementRole::Button, "Simpan", 10, 10, 100, 40),
        el("3", ElementRole::TextField, "Nama", 10, 60, 200, 30),
        el("4", ElementRole::Button, "Batal", 120, 10, 100, 40),
    ];
    let pohon = pohon_semantik(&elemen);
    assert_eq!(pohon.len(), 1);
    assert_eq!(pohon[0].hitung(), 4);
    assert_eq!(pohon[0].anak.len(), 3);
    let jalur = pohon[0].jalur_ke("simpan").unwrap();
    assert_eq!(jalur.len(), 2);
    let mut teks = String::new();
    pohon[0].render(0, &mut teks);
    assert!(teks.contains("tombol \"Simpan\""), "{teks}");
    assert!(
        !teks.contains("rahasia ketikan"),
        "value tidak boleh tampil"
    );
    // Di luar Windows gagal jujur, bukan pohon kosong palsu.
    #[cfg(not(windows))]
    assert!(pohon_semantik_uia().is_err());
}

// ---------- 3. Mode Ajari ----------

#[test]
fn mode_ajari_rekam_parameter_simpan_putar() {
    let dir = temp_dir("ajari");
    let mut perekam = PerekamAjari::new();
    perekam.mulai("rutinitas").unwrap();
    perekam.catat("buka {aplikasi}", "").unwrap();
    perekam.catat("ketik 'halo bos'", "halo").unwrap();
    let skill = perekam.selesai().unwrap();
    assert_eq!(skill.parameter, vec!["aplikasi", "teks1"]);
    let toko = TokoAjaran::baru(&dir);
    toko.simpan(&skill).unwrap();
    let daftar = toko.daftar();
    assert_eq!(daftar.len(), 1);
    assert_eq!(daftar[0], skill);

    let mut nilai = BTreeMap::new();
    nilai.insert("aplikasi".to_string(), "chrome".to_string());
    nilai.insert("teks1".to_string(), "selamat pagi".to_string());
    let dijalankan = Arc::new(Mutex::new(Vec::new()));
    let salinan = Arc::clone(&dijalankan);
    let laporan = putar_ulang_ajaran(
        &skill,
        &nilai,
        move |perintah| {
            salinan.lock().unwrap().push(perintah.to_string());
            Ok(format!("ok {perintah} halo"))
        },
        |_| true,
    );
    assert_eq!(laporan.terverifikasi, 2);
    assert_eq!(
        *dijalankan.lock().unwrap(),
        vec!["buka chrome".to_string(), "ketik selamat pagi".to_string()]
    );
    // Parameter belum diisi = gagal jujur, tidak jalan.
    let laporan = putar_ulang_ajaran(&skill, &BTreeMap::new(), |_| Ok("x".into()), |_| true);
    assert_eq!(laporan.dijalankan, 0);
    // Rahasia tidak dicatat.
    let mut perekam = PerekamAjari::new();
    perekam.mulai("x").unwrap();
    assert!(perekam.catat("password saya hunter2xyz", "").is_err());
}

// ---------- 7. Watchers ----------

#[test]
fn watcher_file_jadwal_jendela_dan_pagar_risiko() {
    let watchers = parse_watchers(
        "laporan|berkas:/tmp/laporan.txt|buka notepad\npagi|jadwal:07:00|buka chrome\nrapat|jendela:Zoom|naikkan volume\nbersih|jadwal:23:00|hapus semua file\n",
    )
    .unwrap();
    assert_eq!(watchers.len(), 4);
    let mut mesin = MesinWatcher::baru(watchers);
    let mut keadaan = KeadaanWatcher {
        menit_lokal: 6 * 60,
        hari_lokal: 100,
        ..Default::default()
    };
    keadaan
        .berkas
        .insert(PathBuf::from("/tmp/laporan.txt"), (10, 1));
    // Poll pertama: garis dasar file, belum jam jadwal.
    assert!(mesin.poll(&keadaan).is_empty());
    // File berubah + jam 07:00 + jendela Zoom muncul.
    keadaan
        .berkas
        .insert(PathBuf::from("/tmp/laporan.txt"), (20, 2));
    keadaan.menit_lokal = 7 * 60;
    keadaan.judul_jendela = vec!["Zoom Meeting".to_string()];
    let keputusan = mesin.poll(&keadaan);
    assert_eq!(keputusan.len(), 3, "{keputusan:?}");
    assert!(keputusan
        .iter()
        .all(|k| matches!(k, KeputusanWatcher::Jalankan { .. })));
    // Tidak menyala ulang tanpa perubahan.
    assert!(mesin.poll(&keadaan).is_empty());
    // Jadwal aksi berisiko ditahan untuk Bos.
    keadaan.menit_lokal = 23 * 60;
    let keputusan = mesin.poll(&keadaan);
    assert_eq!(keputusan.len(), 1);
    assert!(matches!(
        keputusan[0],
        KeputusanWatcher::TahanUntukBos { .. }
    ));
    assert!(aksi_watcher_berisiko("hapus semua file"));
    assert!(!aksi_watcher_berisiko("buka chrome"));
}

// ---------- 2. Shadow workspace CDP ----------

struct MockCdp {
    terkirim: Vec<String>,
    antrean: Vec<String>,
}

impl semar::cdp::WsTransport for MockCdp {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.terkirim.push(text.to_string());
        let json = semar::mcp::Json::parse(text).unwrap();
        let id = json.get("id").and_then(|v| v.as_num()).unwrap_or(0.0) as u64;
        let method = json.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let result = match method {
            "Target.createTarget" => "{\"targetId\":\"tab-latar-1\"}".to_string(),
            "Target.attachToTarget" => "{\"sessionId\":\"sesi-latar-1\"}".to_string(),
            "Page.navigate" => "{\"frameId\":\"frame-1\"}".to_string(),
            "Runtime.evaluate" => "{\"result\":{\"value\":\"isi halaman latar\"}}".to_string(),
            "Target.closeTarget" => "{\"success\":true}".to_string(),
            _ => "{}".to_string(),
        };
        self.antrean
            .push(format!("{{\"id\":{id},\"result\":{result}}}"));
        Ok(())
    }
    fn recv_text(&mut self) -> Result<String, String> {
        if self.antrean.is_empty() {
            Err("antrean mock kosong".to_string())
        } else {
            Ok(self.antrean.remove(0))
        }
    }
}

#[test]
fn shadow_cdp_tab_latar_tanpa_rebut_fokus() {
    let client = semar::cdp::CdpClient::new(MockCdp {
        terkirim: Vec::new(),
        antrean: Vec::new(),
    });
    let mut shadow = ShadowWorkspace::buka(client, "about:blank").unwrap();
    assert_eq!(shadow.target_id, "tab-latar-1");
    shadow.navigasi("https://contoh.id/").unwrap();
    let teks = shadow.teks_halaman(100).unwrap();
    assert_eq!(teks, "isi halaman latar");
    let terkirim = shadow.transport().terkirim.clone();
    // Tab dibuat latar, sesi shadow dipakai, fokus tidak direbut.
    assert!(terkirim[0].contains("Target.createTarget"));
    assert!(
        terkirim[0].contains("\"background\":true"),
        "{}",
        terkirim[0]
    );
    assert!(terkirim.iter().any(|t| t.contains("sesi-latar-1")));
    assert!(
        !terkirim
            .iter()
            .any(|t| t.contains("activateTarget") || t.contains("bringToFront")),
        "{terkirim:?}"
    );
    shadow.tutup().unwrap();
}

// ---------- 6. Barge-in replan ----------

#[test]
fn barge_in_gema_stop_dan_replan() {
    let mut barge = BargeIn::new();
    barge.mulai_bicara("Membuka chrome dan spotify untuk Bos sekarang juga");
    barge.mulai_kerja();
    // Gema ucapan sendiri diabaikan (anti gema v0.9.1 utuh).
    assert_eq!(
        barge.dengar("membuka chrome dan spotify", 0.95, 1_000),
        KeputusanBargeIn::AbaikanGema
    );
    // Mikrofon jeda saat bicara, kecuali stop tembus.
    assert!(!barge.mikrofon_boleh_dengar("buka telegram"));
    assert!(barge.mikrofon_boleh_dengar("stop"));
    // Koreksi sungguhan di tengah kerja = replan.
    let keputusan = barge.dengar("bukan chrome tapi telegram saja", 0.95, 2_000);
    assert!(
        matches!(keputusan, KeputusanBargeIn::Replan { .. }),
        "{keputusan:?}"
    );
    // Stop tembus.
    let mut barge = BargeIn::new();
    barge.mulai_bicara("Sedang menjalankan rencana panjang untuk Bos");
    barge.mulai_kerja();
    let keputusan = barge.dengar("stop berhenti sekarang", 0.95, 3_000);
    assert!(
        matches!(keputusan, KeputusanBargeIn::Berhenti { .. }),
        "{keputusan:?}"
    );
}

// ---------- 4. Embedded SLM ----------

#[test]
fn slm_deteksi_rekomendasi_katalog_dan_hash() {
    assert_eq!(rekomendasi_kelas_slm(None), KelasSlm::Kecil);
    assert_eq!(rekomendasi_kelas_slm(Some(2048)), KelasSlm::Kecil);
    assert_eq!(rekomendasi_kelas_slm(Some(6144)), KelasSlm::Sedang);
    assert_eq!(rekomendasi_kelas_slm(Some(16384)), KelasSlm::Besar);
    let mesin = deteksi_mesin();
    assert!(!mesin.os.is_empty() && !mesin.arch.is_empty());

    let hash = "a".repeat(64);
    let katalog = parse_katalog_slm(&format!(
        "llama.cpp|llama-bin.zip|https://contoh.id/llama.zip|{hash}|30\nmodel|model.gguf|https://contoh.id/model.gguf|{hash}|1100\n"
    ))
    .unwrap();
    assert_eq!(katalog.len(), 2);
    // Hash tidak terpin / URL http ditolak.
    assert!(parse_katalog_slm(
        "llama.cpp|x.zip|https://contoh.id/x.zip|pendek|30\nmodel|m.gguf|https://contoh.id/m.gguf|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa|1\n"
    )
    .is_err());
    assert!(parse_katalog_slm(&format!(
        "llama.cpp|x.zip|http://contoh.id/x.zip|{hash}|30\nmodel|m.gguf|https://contoh.id/m.gguf|{hash}|1\n"
    ))
    .is_err());

    let rencana = rencana_slm(
        MesinTerdeteksi {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            ram_mb: Some(8192),
            gpu: None,
        },
        katalog,
        PathBuf::from("/tmp/slm"),
    );
    assert_eq!(rencana.kelas, KelasSlm::Besar);
    assert_eq!(rencana.total_unduh_mb(), 1130);
    assert!(rencana.ringkasan().contains("di luar paket inti"));

    // Verifikasi hash streaming berkas kecil.
    let dir = temp_dir("slm-hash");
    let berkas = dir.join("model.gguf");
    std::fs::write(&berkas, b"isi model tiruan").unwrap();
    let benar = semar::sha256::sha256_hex(b"isi model tiruan");
    assert!(verifikasi_hash_berkas(&berkas, &benar).unwrap());
    assert!(!verifikasi_hash_berkas(&berkas, &"b".repeat(64)).unwrap());

    let perintah = perintah_llama_server(&dir, "model.gguf", 8080);
    assert!(perintah.iter().any(|a| a == "127.0.0.1"));
    assert!(perintah.iter().any(|a| a == "8080"));
}
