//! Pemeriksaan jendela: revalidasi jendela
//! Windows terhadap pid + citra proses segar (bukan snapshot
//! basi), batch ketik Windows yang diperkecil, dan urutan RAII
//! clipboard agar handle tidak bocor saat EmptyClipboard gagal.
//! Logika murni berjalan di Linux; jalur FFI Windows diperiksa
//! urutan sumbernya karena tidak bisa dieksekusi di sini.

use semar::desktop::{window_snapshot_still_matches, WINDOWS_TYPE_BATCH_UNITS};

const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

#[test]
fn revalidasi_pid_dan_citra_sama_lolos() {
    assert!(window_snapshot_still_matches(
        4242,
        CHROME,
        4242,
        Some(CHROME)
    ));
    // Path Windows tidak peka huruf besar/kecil dan pemisah.
    assert!(window_snapshot_still_matches(
        4242,
        CHROME,
        4242,
        Some("c:/program files/google/chrome/application/CHROME.EXE"),
    ));
    assert!(window_snapshot_still_matches(
        4242,
        &format!("  {CHROME}  "),
        4242,
        Some(CHROME),
    ));
}

#[test]
fn revalidasi_pid_berbeda_ditolak_walau_citra_sama() {
    // Handle dipakai ulang jendela proses lain dengan citra sama.
    assert!(!window_snapshot_still_matches(
        4242,
        CHROME,
        7777,
        Some(CHROME)
    ));
}

#[test]
fn revalidasi_pid_sama_citra_berbeda_ditolak() {
    // Pid dipakai ulang proses lain sesudah proses lama mati.
    assert!(!window_snapshot_still_matches(
        4242,
        CHROME,
        4242,
        Some(r"C:\Windows\System32\cmd.exe"),
    ));
    // Nama berkas sama dari folder lain bukan proses yang sama.
    assert!(!window_snapshot_still_matches(
        4242,
        CHROME,
        4242,
        Some(r"C:\Users\Bos\Downloads\chrome.exe"),
    ));
}

#[test]
fn revalidasi_pid_nol_ditolak() {
    assert!(!window_snapshot_still_matches(0, CHROME, 0, Some(CHROME)));
    assert!(!window_snapshot_still_matches(
        4242,
        CHROME,
        0,
        Some(CHROME)
    ));
    assert!(!window_snapshot_still_matches(
        0,
        CHROME,
        4242,
        Some(CHROME)
    ));
}

#[test]
fn revalidasi_citra_tidak_terbaca_fail_closed() {
    // Keduanya tidak terbaca: pid sama adalah bukti yang ada,
    // judul tetap dicek pemanggil dengan citra segar kosong.
    assert!(window_snapshot_still_matches(4242, "", 4242, None));
    assert!(window_snapshot_still_matches(4242, "", 4242, Some("")));
    assert!(window_snapshot_still_matches(4242, "   ", 4242, None));
    // Snapshot kosong, sekarang terbaca: tidak bisa dibuktikan
    // sama, tolak dan enumerasi ulang untuk snapshot segar.
    assert!(!window_snapshot_still_matches(4242, "", 4242, Some(CHROME)));
    // Snapshot terbaca, sekarang tidak: tidak bisa diverifikasi.
    assert!(!window_snapshot_still_matches(4242, CHROME, 4242, None));
    assert!(!window_snapshot_still_matches(4242, CHROME, 4242, Some("")));
}

#[test]
fn batch_ketik_windows_kecil_antara_4_dan_8_unit() {
    const {
        assert!(WINDOWS_TYPE_BATCH_UNITS >= 4 && WINDOWS_TYPE_BATCH_UNITS <= 8);
    }
    assert_eq!(WINDOWS_TYPE_BATCH_UNITS, 6);
}

fn segment<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source.find(start).expect("awal segmen ditemukan");
    let rest = &source[from..];
    let to = rest.find(end).expect("akhir segmen ditemukan");
    &rest[..to]
}

#[test]
fn sumber_revalidasi_memakai_pid_dan_citra_segar_bukan_snapshot() {
    let source = include_str!("../src/desktop.rs");
    let body = segment(source, "fn revalidate_window", "pub fn focus_app");
    assert!(
        body.contains("GetWindowThreadProcessId(window, &mut process_id)"),
        "revalidasi wajib membaca ulang pid jendela"
    );
    assert!(
        body.contains("identify_process(process_id)"),
        "revalidasi wajib mengidentifikasi ulang citra proses segar"
    );
    assert!(
        body.contains("window_snapshot_still_matches(")
            && body.contains("found.process_id")
            && body.contains("current_image.as_deref()"),
        "pid + citra segar wajib dicocokkan dengan snapshot"
    );
    assert!(
        !body.contains("found.candidate.process_image.clone()"),
        "citra snapshot basi tidak boleh dipakai menilai judul"
    );
    assert!(
        body.contains("process_image: current_image.unwrap_or_default()"),
        "judul dinilai dari citra segar"
    );
}

#[test]
fn sumber_batch_ketik_memakai_konstanta_dan_guard_antar_batch() {
    let source = include_str!("../src/desktop.rs");
    assert_eq!(
        source.matches("batch_units >=").count(),
        1,
        "satu gerbang batch ketik Windows"
    );
    assert!(source.contains("batch_units >= super::WINDOWS_TYPE_BATCH_UNITS"));
    assert!(
        !source.contains("batch_units >= 16"),
        "batch lama 16 unit tidak boleh kembali"
    );
    // Guard identitas fokus tetap diperiksa sebelum batch dikirim.
    let body = segment(
        source,
        "if batch_units >= super::WINDOWS_TYPE_BATCH_UNITS",
        "send(&batch)?;",
    );
    assert!(body.contains("keyboard_guard_identity()? != expected"));
    // Antar-batch juga: pemeriksa fokus elemen persis dan
    // token Berhenti Darurat generasi yang ditangkap sebelum
    // ketik (pengganti aborted() global).
    assert!(body.contains("pemeriksa_fokus()?;"));
    assert!(body.contains("cek_token_berhenti_darurat(token)?;"));
}

#[test]
fn sumber_clipboard_raii_sebelum_cek_empty_tidak_bocor() {
    let source = include_str!("../src/desktop.rs");
    let body = segment(source, "pub fn copy_to_clipboard", "pub fn read_clipboard");
    let alloc = body.find("GlobalAlloc(GMEM_MOVEABLE, bytes)").unwrap();
    let raii = body.find("let mut memory = GlobalMemory(raw);").unwrap();
    let empty_check = body.find("if emptied == 0").unwrap();
    assert!(alloc < raii, "RAII langsung sesudah alokasi");
    assert!(
        raii < empty_check,
        "RAII wajib terpasang sebelum cek EmptyClipboard agar \
         handle dibebaskan drop bila pengosongan gagal"
    );
    assert!(
        !body[alloc..raii].contains("return"),
        "tidak ada jalan keluar antara alokasi dan RAII"
    );
}
