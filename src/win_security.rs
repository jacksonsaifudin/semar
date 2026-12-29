//! Enkripsi rahasia lokal Windows memakai DPAPI
//! (`CryptProtectData` / `CryptUnprotectData`, lingkup pengguna
//! saat ini) tanpa dependensi crate eksternal. Dipakai untuk
//! membungkus isi `otak.json` supaya kunci API penyedia AI tidak
//! lagi tersimpan plaintext di disk Windows. ACL berkas kunci
//! dibatasi ke SID pengguna saat ini lewat
//! `SetNamedSecurityInfoW` (`batasi_acl_berkas_pemilik`);
//! pemanggil (`otak.rs`) jatuh ke icacls bila jalur native
//! gagal, dan kegagalan ACL tidak pernah membatalkan simpan
//! atau memblokir pemilik.
//!
//! Format berkas terbungkus: JSON satu baris
//! `{"semar_dpapi":1,"data":"<base64 ciphertext>"}`. Berkas lama
//! plaintext (JSON konfigurasi langsung) tetap terbaca dan
//! dimigrasikan ke format terbungkus pada simpan berikutnya.
//! Di luar Windows tidak ada DPAPI: pembungkus menolak jujur dan
//! pemanggil menyimpan plaintext berizin 0600 seperti sebelumnya;
//! berkas terbungkus dari Windows yang dibuka di Linux gagal
//! jujur, bukan diam-diam dianggap kosong.
//!
//! FFI terisolasi di berkas ini, per-statement, berkomentar
//! SAFETY, terdaftar di inventaris unsafe SECURITY.md.

/// Penanda format terbungkus DPAPI versi 1 di dalam JSON berkas.
pub const PENANDA_DPAPI: &str = "\"semar_dpapi\":1";

/// Apakah isi berkas adalah bungkus DPAPI (bukan plaintext lama)?
pub fn adalah_bungkus_dpapi(isi: &str) -> bool {
    isi.contains(PENANDA_DPAPI)
}

/// Bungkus plaintext menjadi teks berkas format DPAPI.
/// Hanya Windows; platform lain menolak jujur.
pub fn bungkus_dpapi(plaintext: &[u8]) -> Result<String, String> {
    let ciphertext = encrypt_secret(plaintext)?;
    Ok(format!(
        "{{\"semar_dpapi\":1,\"data\":{}}}\n",
        crate::mandor::escape_json(&crate::cdp::base64_encode(&ciphertext))
    ))
}

/// Buka bungkus DPAPI. `None` bila isi bukan bungkus (plaintext
/// lama: pemanggil membaca apa adanya untuk migrasi).
/// `Some(Err(..))` bila bungkus rusak/tidak bisa dibuka.
pub fn buka_bungkus_dpapi(isi: &str) -> Option<Result<Vec<u8>, String>> {
    if !adalah_bungkus_dpapi(isi) {
        return None;
    }
    let Some(data) = ambil_string_json(isi, "data") else {
        return Some(Err(
            "berkas kunci terbungkus DPAPI rusak: field data tidak ada".to_string(),
        ));
    };
    let ciphertext = match crate::cdp::base64_decode(data) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        _ => {
            return Some(Err(
                "berkas kunci terbungkus DPAPI rusak: data bukan base64 sah".to_string(),
            ))
        }
    };
    Some(decrypt_secret(&ciphertext))
}

/// Ambil nilai string JSON sederhana `"kunci":"nilai"` tanpa
/// escape rumit (base64 tidak memuat karakter yang di-escape).
fn ambil_string_json<'a>(isi: &'a str, kunci: &str) -> Option<&'a str> {
    let pola = format!("\"{kunci}\":\"");
    let mulai = isi.find(&pola)? + pola.len();
    let sisa = &isi[mulai..];
    let akhir = sisa.find('"')?;
    Some(&sisa[..akhir])
}

/// Batasi DACL berkas ke pengguna Windows saat ini saja
/// (GENERIC_ALL untuk SID token proses, warisan diputus lewat
/// PROTECTED_DACL). Hanya Windows; platform lain menolak jujur
/// supaya pemanggil memakai izin Unix 0600 seperti sebelumnya.
/// Kegagalan dikembalikan sebagai `Err` jujur — pemanggil boleh
/// fallback (icacls) dan tidak boleh membatalkan simpan kunci
/// hanya karena ACL gagal.
pub fn batasi_acl_berkas_pemilik(path: &std::path::Path) -> Result<(), String> {
    imp::batasi_acl_berkas_pemilik(path)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::ptr;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn GetLengthSid(sid: *mut c_void) -> u32;
        fn InitializeAcl(acl: *mut c_void, acl_length: u32, acl_revision: u32) -> i32;
        fn AddAccessAllowedAce(
            acl: *mut c_void,
            ace_revision: u32,
            access_mask: u32,
            sid: *mut c_void,
        ) -> i32;
        fn SetNamedSecurityInfoW(
            object_name: *const u16,
            object_type: u32,
            security_information: u32,
            owner: *mut c_void,
            group: *mut c_void,
            dacl: *mut c_void,
            sacl: *mut c_void,
        ) -> u32;
    }

    /// Entropi tambahan tetap: ciphertext hanya terbuka untuk
    /// pengguna Windows yang sama lewat SEMAR, bukan aplikasi
    /// lain milik pengguna yang sama tanpa entropi ini.
    const ENTROPY: &[u8] = b"SEMAR-DPAPI-OTAK-V1";

    fn blob(data: &[u8]) -> Result<DataBlob, String> {
        Ok(DataBlob {
            cb_data: u32::try_from(data.len())
                .map_err(|_| "payload rahasia terlalu besar".to_string())?,
            pb_data: data.as_ptr() as *mut u8,
        })
    }

    fn salin_dan_bebaskan(output: &DataBlob) -> Result<Vec<u8>, String> {
        if output.pb_data.is_null() {
            return Err("DPAPI mengembalikan buffer kosong".to_string());
        }
        // SAFETY: pb_data/cb_data persis hasil Crypt*Data yang
        // sukses; disalin sebelum LocalFree di bawah.
        #[allow(unsafe_code)]
        let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
        let hasil = slice.to_vec();
        // SAFETY: buffer dialokasikan DPAPI (LocalAlloc) dan
        // dibebaskan tepat sekali sesudah disalin.
        #[allow(unsafe_code)]
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(hasil)
    }

    pub fn encrypt_secret(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(plaintext)?;
        let entropy = blob(ENTROPY)?;
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: input/entropy menunjuk buffer hidup selama
        // panggilan; output lokal; UI dilarang (tanpa prompt).
        #[allow(unsafe_code)]
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                &entropy,
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("CryptProtectData gagal mengenkripsi rahasia".to_string());
        }
        salin_dan_bebaskan(&output)
    }

    pub fn decrypt_secret(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(ciphertext)?;
        let entropy = blob(ENTROPY)?;
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: input/entropy menunjuk buffer hidup selama
        // panggilan; output lokal; UI dilarang (tanpa prompt).
        #[allow(unsafe_code)]
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                &entropy,
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(
                "CryptUnprotectData gagal membuka rahasia (berkas dari pengguna/mesin lain?)"
                    .to_string(),
            );
        }
        salin_dan_bebaskan(&output)
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    const ACL_REVISION: u32 = 2;
    const GENERIC_ALL: u32 = 0x1000_0000;
    const SE_FILE_OBJECT: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;

    pub fn batasi_acl_berkas_pemilik(path: &std::path::Path) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        let mut path_w: Vec<u16> = path.as_os_str().encode_wide().collect();
        if path_w.contains(&0) {
            return Err("path berkas kunci memuat NUL".to_string());
        }
        path_w.push(0);

        // SAFETY: pseudo-handle proses saat ini, tidak perlu
        // ditutup dan selalu sah selama proses hidup.
        #[allow(unsafe_code)]
        let proses = unsafe { GetCurrentProcess() };
        let mut token: *mut c_void = ptr::null_mut();
        // SAFETY: token lokal menerima handle token proses;
        // ditutup tepat sekali di semua jalur keluar sesudah ini
        // lewat penutup di bawah.
        #[allow(unsafe_code)]
        let ok = unsafe { OpenProcessToken(proses, TOKEN_QUERY, &mut token) };
        if ok == 0 || token.is_null() {
            return Err("OpenProcessToken gagal membaca token pengguna".to_string());
        }
        let hasil = batasi_dengan_token(token, &path_w);
        // SAFETY: handle token dari OpenProcessToken yang sukses,
        // ditutup tepat sekali sesudah selesai dipakai.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(token);
        }
        hasil
    }

    fn batasi_dengan_token(token: *mut c_void, path_w: &[u16]) -> Result<(), String> {
        // Ukuran buffer TOKEN_USER ditanya dulu (panggilan
        // pertama memang gagal dengan ERROR_INSUFFICIENT_BUFFER
        // dan mengisi return_length).
        let mut perlu: u32 = 0;
        // SAFETY: buffer null + panjang 0 hanya untuk menanyakan
        // ukuran; perlu lokal menerima ukuran yang dibutuhkan.
        #[allow(unsafe_code)]
        unsafe {
            GetTokenInformation(token, TOKEN_USER_CLASS, ptr::null_mut(), 0, &mut perlu);
        }
        if perlu == 0 || perlu > 64 * 1024 {
            return Err("ukuran informasi token pengguna tidak masuk akal".to_string());
        }
        let mut buffer = vec![0u8; perlu as usize];
        let mut terisi: u32 = 0;
        // SAFETY: buffer berukuran perlu byte sesuai jawaban
        // panggilan pertama; token sah selama panggilan.
        #[allow(unsafe_code)]
        let ok = unsafe {
            GetTokenInformation(
                token,
                TOKEN_USER_CLASS,
                buffer.as_mut_ptr() as *mut c_void,
                perlu,
                &mut terisi,
            )
        };
        if ok == 0 {
            return Err("GetTokenInformation gagal membaca SID pengguna".to_string());
        }
        // TOKEN_USER diawali SID_AND_ATTRIBUTES { Sid, Attributes }:
        // kata pertama buffer adalah penunjuk SID.
        // SAFETY: buffer hasil GetTokenInformation yang sukses
        // berukuran minimal satu penunjuk; dibaca tak selaras
        // supaya tidak bergantung pada keselarasan Vec<u8>.
        #[allow(unsafe_code)]
        let sid = unsafe { ptr::read_unaligned(buffer.as_ptr() as *const *mut c_void) };
        if sid.is_null() {
            return Err("SID pengguna kosong".to_string());
        }
        // SAFETY: sid menunjuk SID sah di dalam buffer token
        // yang masih hidup selama fungsi ini.
        #[allow(unsafe_code)]
        let sid_len = unsafe { GetLengthSid(sid) };
        if sid_len == 0 || sid_len > 4096 {
            return Err("panjang SID pengguna tidak masuk akal".to_string());
        }
        // ACL = header 8 byte + ACE (header 4 + mask 4 + SID),
        // dibulatkan ke kelipatan 4 byte; buffer u32 supaya
        // selaras untuk struktur ACL.
        let acl_len = (8 + 8 + sid_len as usize).div_ceil(4) * 4;
        let mut acl = vec![0u32; acl_len / 4];
        let acl_ptr = acl.as_mut_ptr() as *mut c_void;
        // SAFETY: acl_ptr menunjuk buffer acl_len byte yang
        // hidup selama panggilan; revisi ACL standar.
        #[allow(unsafe_code)]
        let ok = unsafe { InitializeAcl(acl_ptr, acl_len as u32, ACL_REVISION) };
        if ok == 0 {
            return Err("InitializeAcl gagal menyiapkan DACL berkas kunci".to_string());
        }
        // SAFETY: ACL terinisialisasi dan cukup besar untuk satu
        // ACE GENERIC_ALL bagi SID pengguna di buffer token.
        #[allow(unsafe_code)]
        let ok = unsafe { AddAccessAllowedAce(acl_ptr, ACL_REVISION, GENERIC_ALL, sid) };
        if ok == 0 {
            return Err("AddAccessAllowedAce gagal menyiapkan DACL berkas kunci".to_string());
        }
        // SAFETY: path_w NUL-terminated, acl hidup selama
        // panggilan; owner/group/sacl null berarti tidak diubah,
        // DACL diganti dan warisan diputus (PROTECTED).
        #[allow(unsafe_code)]
        let kode = unsafe {
            SetNamedSecurityInfoW(
                path_w.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                acl_ptr,
                ptr::null_mut(),
            )
        };
        if kode != 0 {
            return Err(format!(
                "SetNamedSecurityInfoW gagal membatasi ACL berkas kunci (kode {kode})"
            ));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn encrypt_secret(_plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI hanya tersedia di Windows".to_string())
    }
    pub fn batasi_acl_berkas_pemilik(_path: &std::path::Path) -> Result<(), String> {
        Err("ACL SetNamedSecurityInfoW hanya tersedia di Windows".to_string())
    }
    pub fn decrypt_secret(_ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Err(
            "berkas kunci terbungkus DPAPI Windows tidak bisa dibuka di platform ini; \
             simpan ulang kunci dari panel di mesin ini"
                .to_string(),
        )
    }
}

pub use imp::{decrypt_secret, encrypt_secret};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaintext_lama_bukan_bungkus() {
        let lama = "{\"provider\":\"groq\",\"key\":\"x\"}\n";
        assert!(!adalah_bungkus_dpapi(lama));
        assert!(buka_bungkus_dpapi(lama).is_none());
    }

    #[test]
    fn bungkus_rusak_ditolak_jujur() {
        // Penanda ada tetapi data bukan base64 sah.
        let rusak = "{\"semar_dpapi\":1,\"data\":\"!!!\"}\n";
        assert!(matches!(buka_bungkus_dpapi(rusak), Some(Err(_))));
        // Penanda ada tetapi field data hilang.
        let hilang = "{\"semar_dpapi\":1}\n";
        assert!(matches!(buka_bungkus_dpapi(hilang), Some(Err(_))));
    }

    #[cfg(not(windows))]
    #[test]
    fn luar_windows_menolak_jujur() {
        assert!(bungkus_dpapi(b"rahasia").is_err());
        let bungkus = "{\"semar_dpapi\":1,\"data\":\"U0VNQVI=\"}\n";
        assert!(matches!(buka_bungkus_dpapi(bungkus), Some(Err(_))));
    }

    #[cfg(not(windows))]
    #[test]
    fn acl_native_luar_windows_menolak_jujur() {
        let hasil = batasi_acl_berkas_pemilik(std::path::Path::new("otak.json"));
        assert!(hasil.is_err());
    }

    #[cfg(windows)]
    #[test]
    fn roundtrip_dpapi_windows() {
        let teks = bungkus_dpapi(b"{\"provider\":\"groq\",\"key\":\"rahasia\"}").unwrap();
        assert!(adalah_bungkus_dpapi(&teks));
        assert!(!teks.contains("rahasia"));
        let terbuka = buka_bungkus_dpapi(&teks).unwrap().unwrap();
        assert_eq!(terbuka, b"{\"provider\":\"groq\",\"key\":\"rahasia\"}");
    }
}
