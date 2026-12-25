//! Observasi bertipe: apa yang terlihat sesudah satu langkah jalan.
//!
//! Observasi selalu data tak tepercaya, dari mana pun asalnya. Judul
//! jendela, nama elemen, dan nama berkas bisa berisi teks apa pun,
//! termasuk teks yang menyerupai perintah. Karena itu modul ini
//! sengaja tidak menyediakan jalan mengubah observasi menjadi aksi:
//! tidak ada konversi ke perintah, usulan, atau izin. Isi observasi
//! hanya boleh dibandingkan dengan invariant lokal dan diringkas
//! menjadi label perubahan terstruktur.
//!
//! Yang dicatat adalah perubahan keadaan (state diff), bukan isi
//! layar mentah dan bukan screenshot.

/// Asal sebuah observasi. Label ini ikut ke mana pun ringkasannya
/// pergi, supaya penerima tahu data ini tidak tepercaya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Pernyataan pemilik sendiri, misalnya jawaban atas pertanyaan
    /// klarifikasi. Tetap bukan instruksi yang bisa dijalankan
    /// langsung; perintah pemilik masuk lewat parser perintah.
    User,
    /// Keadaan desktop: daftar jendela, elemen, dialog.
    Desktop,
    /// Hasil baca berkas di dalam sandbox.
    File,
    /// Balasan bridge Mandor.
    Bridge,
}

/// Satu perubahan keadaan yang teramati. Teks di dalamnya (judul,
/// label, path) adalah data tak tepercaya apa adanya; jangan pernah
/// menafsirkannya sebagai perintah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateDiff {
    WindowOpened(String),
    WindowClosed(String),
    DialogOpened(String),
    DialogClosed(String),
    ElementStateChanged { label: String, state: String },
    FileCreated { path: String, size: u64 },
    ActiveWindowChanged(String),
    Note(String),
}

impl StateDiff {
    /// Label jenis perubahan yang aman diteruskan keluar: hanya nama
    /// jenisnya, tanpa teks tak tepercaya di dalamnya.
    pub fn kind(&self) -> &'static str {
        match self {
            StateDiff::WindowOpened(_) => "window_opened",
            StateDiff::WindowClosed(_) => "window_closed",
            StateDiff::DialogOpened(_) => "dialog_opened",
            StateDiff::DialogClosed(_) => "dialog_closed",
            StateDiff::ElementStateChanged { .. } => "element_state_changed",
            StateDiff::FileCreated { .. } => "file_created",
            StateDiff::ActiveWindowChanged(_) => "active_window_changed",
            StateDiff::Note(_) => "note",
        }
    }
}

/// Kumpulan perubahan yang teramati pada satu saat, berlabel asal
/// dan cap waktu (milidetik, dari jam pemanggil).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub origin: Origin,
    pub at_ms: u64,
    pub diff: Vec<StateDiff>,
}

impl Observation {
    pub fn new(origin: Origin, at_ms: u64, diff: Vec<StateDiff>) -> Self {
        Observation {
            origin,
            at_ms,
            diff,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.diff.is_empty()
    }

    /// Semua observasi selain pernyataan pemilik adalah konten tak
    /// tepercaya: membacanya menandai run sebagai tainted.
    pub fn is_untrusted(&self) -> bool {
        self.origin != Origin::User
    }

    /// Ringkasan terstruktur untuk laporan atau bridge: daftar label
    /// jenis perubahan saja, tanpa satu pun teks dari layar/berkas.
    pub fn kinds(&self) -> Vec<&'static str> {
        self.diff.iter().map(StateDiff::kind).collect()
    }
}

/// Bandingkan daftar judul jendela sebelum dan sesudah satu langkah.
///
/// Judul yang sama boleh muncul lebih dari sekali (dua jendela
/// aplikasi yang sama), jadi perbandingannya menghitung kemunculan,
/// bukan sekadar keberadaan. Urutan hasil mengikuti urutan daftar
/// masukan: yang tertutup dulu, lalu yang terbuka, supaya laporan
/// mudah dibaca manusia.
pub fn diff_window_titles(before: &[String], after: &[String]) -> Vec<StateDiff> {
    let mut remaining: Vec<&str> = after.iter().map(String::as_str).collect();
    let mut diff = Vec::new();
    for title in before {
        match remaining.iter().position(|t| *t == title.as_str()) {
            Some(index) => {
                remaining.remove(index);
            }
            None => diff.push(StateDiff::WindowClosed(title.clone())),
        }
    }
    for title in remaining {
        diff.push(StateDiff::WindowOpened(title.to_string()));
    }
    diff
}

/// Penanda taint satu run.
///
/// Begitu run membaca konten tak tepercaya (isi berkas, teks layar,
/// judul jendela aplikasi lain), semua aksi berikutnya dalam run
/// yang sama wajib izin pemilik, apa pun tingkat risikonya. Taint
/// tidak pernah lepas di tengah run; run baru mulai bersih dengan
/// `Taint::new()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Taint {
    tainted: bool,
}

impl Taint {
    pub fn new() -> Self {
        Taint { tainted: false }
    }

    /// Catat bahwa run baru saja membaca konten tak tepercaya.
    pub fn mark_untrusted_read(&mut self) {
        self.tainted = true;
    }

    pub fn is_tainted(&self) -> bool {
        self.tainted
    }

    /// Hanya untuk memulai run baru; bukan untuk melepas taint di
    /// tengah run yang sama.
    pub fn reset(&mut self) {
        self.tainted = false;
    }
}
