//! Pencarian web SEMAR (TinyFish + Keenable): parser murni,
//! urutan cadangan, tanpa kunci, kunci tidak bocor, format
//! sumber, dan simpan/muat berkas kunci. Semua jaringan
//! diganti pengirim tiruan (mock); tidak ada panggilan keluar.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use semar::pencarian::{
    ambil_halaman_dengan_pengirim, cari_dengan_pengirim, format_jawaban, parse_keenable,
    parse_tinyfish, parse_tinyfish_fetch, BalasanHttp, CurlPengirim, HasilCari, PencarianConfig,
    Pengirim, PermintaanHttp,
};

const KUNCI_TINYFISH: &str = "tf-kunci-rahasia-uji-123";
const KUNCI_KEENABLE: &str = "kn-kunci-rahasia-uji-456";

/// Pengirim tiruan: membalas antrean balasan dan mencatat
/// semua permintaan yang diterimanya.
struct PengirimTiruan {
    antrean: Mutex<VecDeque<Result<BalasanHttp, String>>>,
    tercatat: Mutex<Vec<PermintaanHttp>>,
}

impl PengirimTiruan {
    fn baru(balasan: Vec<Result<BalasanHttp, String>>) -> Self {
        Self {
            antrean: Mutex::new(balasan.into()),
            tercatat: Mutex::new(Vec::new()),
        }
    }

    fn jumlah_panggilan(&self) -> usize {
        self.tercatat.lock().unwrap().len()
    }
}

impl Pengirim for PengirimTiruan {
    fn kirim(&self, permintaan: &PermintaanHttp) -> Result<BalasanHttp, String> {
        self.tercatat.lock().unwrap().push(permintaan.clone());
        self.antrean
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("mock kehabisan balasan".to_string()))
    }
}

fn balasan(status: u16, badan: &str) -> Result<BalasanHttp, String> {
    Ok(BalasanHttp {
        status,
        header: Vec::new(),
        badan: badan.to_string(),
    })
}

fn balasan_header(
    status: u16,
    header: Vec<(String, String)>,
    badan: &str,
) -> Result<BalasanHttp, String> {
    Ok(BalasanHttp {
        status,
        header,
        badan: badan.to_string(),
    })
}

fn config_kedua() -> PencarianConfig {
    PencarianConfig::new(Some(KUNCI_TINYFISH), Some(KUNCI_KEENABLE)).unwrap()
}

const BADAN_TINYFISH: &str = r#"{"query":"harga beras","results":[
  {"position":1,"site_name":"Contoh","title":"Harga Beras Naik","snippet":"Harga beras naik di pasar.","url":"https://contoh.id/beras"},
  {"position":2,"site_name":"Lain","title":"Beras Turun","snippet":"Di tempat lain turun.","url":"https://lain.id/beras"},
  {"position":3,"title":"Duplikat","snippet":"sama","url":"https://contoh.id/beras"},
  {"position":4,"title":"Jahat","snippet":"x","url":"javascript:alert(1)"}
],"total_results":4,"page":0}"#;

#[test]
fn parse_tinyfish_hasil_bersih() {
    let hasil = parse_tinyfish(BADAN_TINYFISH).unwrap();
    assert_eq!(hasil.len(), 2, "duplikat dan URL tidak sah dibuang");
    assert_eq!(hasil[0].judul, "Harga Beras Naik");
    assert_eq!(hasil[0].url, "https://contoh.id/beras");
    assert_eq!(hasil[0].cuplikan, "Harga beras naik di pasar.");
    assert_eq!(hasil[0].sumber, "TinyFish");
    assert!(parse_tinyfish("bukan json").is_err());
    assert!(parse_tinyfish(r#"{"error":"jatah habis"}"#).is_err());
    assert!(parse_tinyfish(r#"{"results":[]}"#).unwrap().is_empty());
}

#[test]
fn parse_tinyfish_fetch_halaman_dan_errors() {
    let badan = r#"{"results":[
      {"url":"https://contoh.id/a","final_url":"https://contoh.id/a2","title":"Judul A","text":"Isi utama\nBaris kedua."}
    ],"errors":[{"url":"https://contoh.id/b","error":"bot_blocked"}]}"#;
    let halaman = parse_tinyfish_fetch(badan).unwrap();
    assert_eq!(halaman.len(), 1);
    assert_eq!(halaman[0].url_akhir, "https://contoh.id/a2");
    assert_eq!(halaman[0].judul, "Judul A");
    assert!(halaman[0].teks.contains("Baris kedua."));

    let gagal = parse_tinyfish_fetch(
        r#"{"results":[],"errors":[{"url":"https://contoh.id/b","error":"login_required"}]}"#,
    )
    .unwrap_err();
    assert!(gagal.contains("login_required"), "{gagal}");
}

#[test]
fn parse_keenable_jsonrpc_teks_json() {
    let badan = r#"{"jsonrpc":"2.0","id":2,"result":{"content":[
      {"type":"text","text":"[{\"title\":\"Judul K\",\"url\":\"https://keenable.id/x\",\"snippet\":\"Cuplikan K.\"}]"}
    ]}}"#;
    let hasil = parse_keenable(badan).unwrap();
    assert_eq!(hasil.len(), 1);
    assert_eq!(hasil[0].judul, "Judul K");
    assert_eq!(hasil[0].sumber, "Keenable");
}

#[test]
fn parse_keenable_sse_dan_teks_markdown() {
    let badan = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"session_id: abc\\n1. [Judul Satu](https://satu.id/a)\\nCuplikan satu.\\n\\nJudul Dua\\nURL: https://dua.id/b\\nCuplikan dua.\"}]}}\n\n";
    let hasil = parse_keenable(badan).unwrap();
    assert_eq!(hasil.len(), 2, "{hasil:?}");
    assert_eq!(hasil[0].judul, "Judul Satu");
    assert_eq!(hasil[0].url, "https://satu.id/a");
    assert_eq!(hasil[0].cuplikan, "Cuplikan satu.");
    assert_eq!(hasil[1].judul, "Judul Dua");
    assert_eq!(hasil[1].url, "https://dua.id/b");
    assert_eq!(hasil[1].cuplikan, "Cuplikan dua.");
}

#[test]
fn parse_keenable_galat_rpc_dan_is_error() {
    let rpc = parse_keenable(
        r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"saldo habis"}}"#,
    )
    .unwrap_err();
    assert!(rpc.contains("saldo habis"), "{rpc}");

    let is_error = parse_keenable(
        r#"{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[{"type":"text","text":"kueri ditolak"}]}}"#,
    )
    .unwrap_err();
    assert!(is_error.contains("kueri ditolak"), "{is_error}");
}

#[test]
fn tanpa_kunci_galat_jujur_sebut_panel_tanpa_jaringan() {
    let pengirim = PengirimTiruan::baru(vec![]);
    let galat =
        cari_dengan_pengirim(&PencarianConfig::kosong(), "harga beras", &pengirim).unwrap_err();
    assert!(galat.contains("panel"), "{galat}");
    assert!(galat.contains("TinyFish"), "{galat}");
    assert_eq!(pengirim.jumlah_panggilan(), 0);
}

#[test]
fn tinyfish_sukses_keenable_tidak_dipanggil() {
    let pengirim = PengirimTiruan::baru(vec![balasan(200, BADAN_TINYFISH)]);
    let hasil = cari_dengan_pengirim(&config_kedua(), "harga beras & gula", &pengirim).unwrap();
    assert_eq!(hasil.len(), 2);
    assert_eq!(pengirim.jumlah_panggilan(), 1);
    let tercatat = pengirim.tercatat.lock().unwrap();
    let permintaan = &tercatat[0];
    assert_eq!(permintaan.metode, "GET");
    assert!(
        permintaan
            .url
            .starts_with("https://api.search.tinyfish.ai?query=harga%20beras%20%26%20gula"),
        "{}",
        permintaan.url
    );
    assert!(permintaan.url.contains("language=id"), "{}", permintaan.url);
    assert!(permintaan
        .header
        .iter()
        .any(|(n, v)| n == "X-API-Key" && v == KUNCI_TINYFISH));
}

#[test]
fn tinyfish_gagal_jatuh_ke_keenable_dengan_sesi_mcp() {
    let init = balasan_header(
        200,
        vec![("mcp-session-id".to_string(), "sesi-uji-1".to_string())],
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}}}}"#,
    );
    let notif = balasan(202, "");
    let cari = balasan(
        200,
        r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"[{\"title\":\"Dari Keenable\",\"url\":\"https://keenable.id/y\",\"snippet\":\"Cadangan.\"}]"}]}}"#,
    );
    let pengirim = PengirimTiruan::baru(vec![
        balasan(503, r#"{"message":"sedang sibuk"}"#),
        init,
        notif,
        cari,
    ]);
    let hasil = cari_dengan_pengirim(&config_kedua(), "harga beras", &pengirim).unwrap();
    assert_eq!(hasil.len(), 1);
    assert_eq!(hasil[0].sumber, "Keenable");

    let tercatat = pengirim.tercatat.lock().unwrap();
    assert_eq!(
        tercatat.len(),
        4,
        "tinyfish + initialize + notif + tools/call"
    );
    assert!(tercatat[1].badan.contains("\"initialize\""));
    assert!(tercatat[2].badan.contains("notifications/initialized"));
    assert!(tercatat[3].badan.contains("search_web_pages"));
    assert!(tercatat[3].badan.contains("\"max_results\":8"));
    assert!(tercatat[3].badan.contains("\"objective\""));
    // Sesi MCP dari initialize diteruskan, kunci Keenable di header.
    assert!(tercatat[3]
        .header
        .iter()
        .any(|(n, v)| n == "Mcp-Session-Id" && v == "sesi-uji-1"));
    assert!(tercatat[3]
        .header
        .iter()
        .any(|(n, v)| n == "X-API-Key" && v == KUNCI_KEENABLE));
}

#[test]
fn kedua_layanan_gagal_galat_gabungan_tanpa_kunci() {
    let pengirim = PengirimTiruan::baru(vec![
        balasan(
            401,
            &format!(r#"{{"message":"kunci {KUNCI_TINYFISH} tidak sah"}}"#),
        ),
        balasan(
            401,
            &format!(r#"{{"message":"kunci {KUNCI_KEENABLE} tidak sah"}}"#),
        ),
    ]);
    let galat = cari_dengan_pengirim(&config_kedua(), "harga beras", &pengirim).unwrap_err();
    assert!(galat.contains("TinyFish"), "{galat}");
    assert!(galat.contains("Keenable"), "{galat}");
    assert!(!galat.contains(KUNCI_TINYFISH), "kunci bocor: {galat}");
    assert!(!galat.contains(KUNCI_KEENABLE), "kunci bocor: {galat}");
}

#[test]
fn kunci_tidak_bocor_di_debug_dan_argumen_curl() {
    let config = config_kedua();
    let debug_config = format!("{config:?}");
    assert!(!debug_config.contains(KUNCI_TINYFISH), "{debug_config}");
    assert!(!debug_config.contains(KUNCI_KEENABLE), "{debug_config}");
    assert!(debug_config.contains("[REDACTED]"), "{debug_config}");
    assert!(!config.ringkasan().contains(KUNCI_TINYFISH));

    let permintaan = PermintaanHttp {
        metode: "GET",
        url: "https://api.search.tinyfish.ai?query=uji&language=id".to_string(),
        header: vec![("X-API-Key".to_string(), KUNCI_TINYFISH.to_string())],
        badan: String::new(),
    };
    let debug_permintaan = format!("{permintaan:?}");
    assert!(
        !debug_permintaan.contains(KUNCI_TINYFISH),
        "{debug_permintaan}"
    );

    // Kunci hanya di konfigurasi stdin curl, tidak di argumen proses.
    let argumen = CurlPengirim::argumen_curl(&PathBuf::from("/tmp/header-uji.tmp"));
    assert!(
        argumen.iter().all(|a| !a.contains(KUNCI_TINYFISH)),
        "{argumen:?}"
    );
    assert_eq!(argumen[0], "-q");
    assert!(argumen.iter().any(|a| a == "--max-time"));
    assert!(argumen.iter().any(|a| a == "15"));
    let konfigurasi = CurlPengirim::konfigurasi_curl(&permintaan, None);
    assert!(konfigurasi.contains(KUNCI_TINYFISH));
    assert!(konfigurasi.contains("X-API-Key"));
}

#[test]
fn format_jawaban_menyebut_sumber_tautan() {
    let hasil = vec![HasilCari {
        judul: "Harga Beras Naik".to_string(),
        url: "https://contoh.id/beras".to_string(),
        cuplikan: "Harga beras naik di pasar.".to_string(),
        sumber: "TinyFish".to_string(),
    }];
    let jawaban = format_jawaban("harga beras", &hasil);
    assert!(jawaban.contains("Harga Beras Naik"), "{jawaban}");
    assert!(
        jawaban.contains("Sumber: https://contoh.id/beras"),
        "{jawaban}"
    );
    assert!(jawaban.contains("TinyFish"), "{jawaban}");

    let kosong = format_jawaban("sesuatu", &[]);
    assert!(kosong.contains("Tidak ada hasil"), "{kosong}");
}

#[test]
fn ambil_halaman_mock_dan_validasi_url() {
    let pengirim = PengirimTiruan::baru(vec![balasan(
        200,
        r#"{"results":[{"url":"https://contoh.id/a","final_url":"https://contoh.id/a","title":"A","text":"isi"}],"errors":[]}"#,
    )]);
    let halaman =
        ambil_halaman_dengan_pengirim(&config_kedua(), &["https://contoh.id/a"], &pengirim)
            .unwrap();
    assert_eq!(halaman[0].teks, "isi");
    let tercatat = pengirim.tercatat.lock().unwrap();
    assert_eq!(tercatat[0].url, "https://api.fetch.tinyfish.ai");
    assert!(tercatat[0].badan.contains("\"format\":\"markdown\""));
    drop(tercatat);

    // URL tidak sah ditolak sebelum jaringan.
    let pengirim = PengirimTiruan::baru(vec![]);
    let galat = ambil_halaman_dengan_pengirim(&config_kedua(), &["file:///etc/passwd"], &pengirim)
        .unwrap_err();
    assert!(galat.contains("tidak sah"), "{galat}");
    assert_eq!(pengirim.jumlah_panggilan(), 0);

    // Tanpa kunci TinyFish: galat jujur menyebut panel.
    let hanya_keenable = PencarianConfig::new(None, Some(KUNCI_KEENABLE)).unwrap();
    let galat = ambil_halaman_dengan_pengirim(
        &hanya_keenable,
        &["https://contoh.id/a"],
        &PengirimTiruan::baru(vec![]),
    )
    .unwrap_err();
    assert!(galat.contains("panel"), "{galat}");
}

fn dir_uji(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-pencarian-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn simpan_muat_kunci_terpisah_0600() {
    let dir = dir_uji("simpan");
    let path = dir.join("pencarian.json");
    config_kedua().simpan(&path).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "berkas kunci wajib 0600");
    }

    let dimuat = PencarianConfig::muat(&path);
    assert!(dimuat.ada_tinyfish());
    assert!(dimuat.ada_keenable());
    assert!(!format!("{dimuat:?}").contains(KUNCI_TINYFISH));

    // Satu layanan saja tetap tersimpan terpisah.
    PencarianConfig::new(Some(KUNCI_TINYFISH), None)
        .unwrap()
        .simpan(&path)
        .unwrap();
    let dimuat = PencarianConfig::muat(&path);
    assert!(dimuat.ada_tinyfish());
    assert!(!dimuat.ada_keenable());

    PencarianConfig::hapus(&path).unwrap();
    assert!(!PencarianConfig::muat(&path).ada_kunci());

    // Berkas rusak = belum dipasang, bukan panik.
    std::fs::write(&path, "bukan json{{{").unwrap();
    assert!(!PencarianConfig::muat(&path).ada_kunci());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kunci_dengan_spasi_ditolak_tanpa_memantulkan_isi() {
    let galat = PencarianConfig::new(Some("kunci ada spasi"), None).unwrap_err();
    assert!(!galat.contains("kunci ada spasi"), "{galat}");
    assert!(galat.contains("TinyFish"), "{galat}");
}
