//! Jembatan SEMAR PC <-> Termux Android 2-Arah (100% Pure Rust v0.9.8, nol dependensi crate).
//! Fitur keamanan & protokol:
//! - SHA-256 (FIPS 180-4) + HMAC-SHA256 (RFC 2104) + perbandingan waktu-tetap (`ct_eq`)
//! - Anti-replay nonce cache (maks 1024 nonce aktif) + jendela stempel waktu +/- 60 detik
//! - Allowlist jaringan ketat: hanya Loopback, LAN RFC1918, dan Tailscale/CGNAT (`100.64.0.0/10`)
//! - Rate-limiter & lockout IP otomatis (5 gagal beruntun -> kunci 5 menit)
//! - Pembentuk perintah `termux-api` berbasis argv (nol injeksi shell)

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

pub const MAX_NONCE_CACHE: usize = 1024;
pub const TOLERANSI_WAKTU_DETIK: u64 = 60;
pub const MAX_GAGAL_AUTH: u32 = 5;
pub const DURASI_LOCKOUT_DETIK: u64 = 300;
pub const MAX_TRACKED_IPS: usize = 256;

const K_SHA256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Implementasi murni SHA-256 (FIPS 180-4) tanpa crate eksternal.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K_SHA256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, val) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    bytes_to_hex(&sha256(data))
}

/// Implementasi murni HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let kh = sha256(key);
        k_block[..32].copy_from_slice(&kh);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut o_key_pad = [0x5cu8; 64];
    let mut i_key_pad = [0x36u8; 64];
    for i in 0..64 {
        o_key_pad[i] ^= k_block[i];
        i_key_pad[i] ^= k_block[i];
    }

    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&i_key_pad);
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&o_key_pad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

/// Perbandingan slice waktu-tetap (anti timing-attack).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Hanya mengizinkan IP Loopback, LAN privat (RFC1918), atau Tailscale/CGNAT (`100.64.0.0/10`).
pub fn ip_peer_diizinkan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || is_tailscale_cgnat(v4),
        IpAddr::V6(v6) => v6.is_loopback(),
    }
}

fn is_tailscale_cgnat(v4: Ipv4Addr) -> bool {
    let [a, b, _, _] = v4.octets();
    a == 100 && (64..=127).contains(&b)
}

pub fn valid_token_pairing(token: &str) -> bool {
    if let Some(hex) = token.strip_prefix("semar_termux_") {
        hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaketTermux {
    pub timestamp_unix: u64,
    pub nonce: String,
    pub jenis: String,
    pub payload: String,
    pub signature_hex: String,
}

impl PaketTermux {
    fn build_canonical(timestamp_unix: u64, nonce: &str, jenis: &str, payload: &str) -> Vec<u8> {
        // Length-prefixed binary framing: 100% bebas ambiguitas delimiter.
        let mut buf = Vec::with_capacity(8 + 12 + nonce.len() + jenis.len() + payload.len());
        buf.extend_from_slice(&timestamp_unix.to_be_bytes());
        for part in [nonce, jenis, payload] {
            let len = u32::try_from(part.len()).unwrap_or(u32::MAX);
            buf.extend_from_slice(&len.to_be_bytes());
            buf.extend_from_slice(part.as_bytes());
        }
        buf
    }

    pub fn tanda_tangani(
        secret: &[u8],
        timestamp_unix: u64,
        nonce: impl Into<String>,
        jenis: impl Into<String>,
        payload: impl Into<String>,
    ) -> Self {
        let nonce = nonce.into();
        let jenis = jenis.into();
        let payload = payload.into();
        let canonical = Self::build_canonical(timestamp_unix, &nonce, &jenis, &payload);
        let sig = bytes_to_hex(&hmac_sha256(secret, &canonical));
        Self {
            timestamp_unix,
            nonce,
            jenis,
            payload,
            signature_hex: sig,
        }
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        Self::build_canonical(self.timestamp_unix, &self.nonce, &self.jenis, &self.payload)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AksiHpTermux {
    Notifikasi { judul: String, isi: String },
    BicaraTts { teks: String },
    SetClipboard { teks: String },
    CekBaterai,
    Senter { nyala: bool },
    Getar { durasi_ms: u32 },
}

impl AksiHpTermux {
    /// Menghasilkan `(program, args)` aman tanpa shell (anti command injection).
    pub fn ke_argv(&self) -> (&'static str, Vec<String>) {
        match self {
            Self::Notifikasi { judul, isi } => (
                "termux-notification",
                vec![
                    "--title".into(),
                    judul.clone(),
                    "--content".into(),
                    isi.clone(),
                ],
            ),
            Self::BicaraTts { teks } => (
                "termux-tts-speak",
                vec!["-l".into(), "id".into(), teks.clone()],
            ),
            Self::SetClipboard { teks } => ("termux-clipboard-set", vec![teks.clone()]),
            Self::CekBaterai => ("termux-battery-status", Vec::new()),
            Self::Senter { nyala } => (
                "termux-torch",
                vec![if *nyala { "on".into() } else { "off".into() }],
            ),
            Self::Getar { durasi_ms } => (
                "termux-vibrate",
                vec!["-d".into(), (*durasi_ms).clamp(50, 2000).to_string()],
            ),
        }
    }
}

struct CatatanGagalIp {
    gagal: u32,
    terkunci_sampai: Option<Instant>,
}

pub struct GerbangTermux {
    secret: Vec<u8>,
    nonce_order: VecDeque<String>,
    nonce_set: HashSet<String>,
    rate_ip: HashMap<IpAddr, CatatanGagalIp>,
}

impl GerbangTermux {
    pub fn baru(token_pairing: &str) -> Result<Self, String> {
        if !valid_token_pairing(token_pairing) {
            return Err("token pairing wajib berformat semar_termux_<64-hex>".to_string());
        }
        Ok(Self {
            secret: token_pairing.as_bytes().to_vec(),
            nonce_order: VecDeque::with_capacity(MAX_NONCE_CACHE),
            nonce_set: HashSet::with_capacity(MAX_NONCE_CACHE),
            rate_ip: HashMap::new(),
        })
    }

    pub fn verifikasi_paket(
        &mut self,
        peer_ip: IpAddr,
        paket: &PaketTermux,
        waktu_unix_sekarang: u64,
        mono_sekarang: Instant,
    ) -> Result<(), String> {
        if !ip_peer_diizinkan(peer_ip) {
            return Err(format!(
                "IP publik {peer_ip} ditolak; hanya LAN/Tailscale/Loopback"
            ));
        }

        if let Some(st) = self.rate_ip.get_mut(&peer_ip) {
            if let Some(until) = st.terkunci_sampai {
                if mono_sekarang < until {
                    return Err(
                        "terlalu banyak kegagalan autentikasi; IP terkunci sementara".to_string(),
                    );
                }
                // Masa lockout selesai: reset penghitung agar tidak langsung terkunci lagi pada 1 salah ketik.
                st.gagal = 0;
                st.terkunci_sampai = None;
            }
        }

        if paket.nonce.len() < 12 || paket.nonce.len() > 128 {
            self.catat_gagal(peer_ip, mono_sekarang);
            return Err("panjang nonce tidak sah".to_string());
        }

        let selisih = waktu_unix_sekarang.abs_diff(paket.timestamp_unix);
        if selisih > TOLERANSI_WAKTU_DETIK {
            self.catat_gagal(peer_ip, mono_sekarang);
            return Err("stempel waktu paket kedaluwarsa atau meleset >60 detik".to_string());
        }

        if self.nonce_set.contains(&paket.nonce) {
            self.catat_gagal(peer_ip, mono_sekarang);
            return Err("replay attack terdeteksi (nonce sudah pernah dipakai)".to_string());
        }

        let expected_hex = bytes_to_hex(&hmac_sha256(&self.secret, &paket.canonical_bytes()));
        if !ct_eq(
            expected_hex.as_bytes(),
            paket.signature_hex.to_ascii_lowercase().as_bytes(),
        ) {
            self.catat_gagal(peer_ip, mono_sekarang);
            return Err("tanda tangan HMAC-SHA256 tidak sah".to_string());
        }

        // Sukses: simpan nonce & reset hitungan gagal IP
        if self.nonce_order.len() >= MAX_NONCE_CACHE {
            if let Some(lama) = self.nonce_order.pop_front() {
                self.nonce_set.remove(&lama);
            }
        }
        self.nonce_order.push_back(paket.nonce.clone());
        self.nonce_set.insert(paket.nonce.clone());
        self.rate_ip.remove(&peer_ip);
        Ok(())
    }

    fn catat_gagal(&mut self, ip: IpAddr, sekarang: Instant) {
        if self.rate_ip.len() >= MAX_TRACKED_IPS && !self.rate_ip.contains_key(&ip) {
            self.rate_ip
                .retain(|_, v| v.terkunci_sampai.map(|u| sekarang < u).unwrap_or(false));
        }
        let entri = self.rate_ip.entry(ip).or_insert(CatatanGagalIp {
            gagal: 0,
            terkunci_sampai: None,
        });
        entri.gagal = entri.gagal.saturating_add(1);
        if entri.gagal >= MAX_GAGAL_AUTH {
            entri.terkunci_sampai = Some(sekarang + Duration::from_secs(DURASI_LOCKOUT_DETIK));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vektor_uji_resmi_sha256_dan_hmac_sha256() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        assert_eq!(
            bytes_to_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn verifikasi_tailscale_anti_replay_dan_lockout() {
        let token = format!("semar_termux_{}", "a1".repeat(32));
        let mut gerbang = GerbangTermux::baru(&token).expect("token valid");
        let tailscale_ip = IpAddr::V4(Ipv4Addr::new(100, 101, 42, 7));
        let publik_ip = IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8));
        let now_unix = 1_798_000_000;
        let now_mono = Instant::now();

        let pkt = PaketTermux::tanda_tangani(
            token.as_bytes(),
            now_unix,
            "nonce_acak_0001",
            "perintah",
            "status",
        );
        assert!(gerbang
            .verifikasi_paket(publik_ip, &pkt, now_unix, now_mono)
            .is_err());
        assert!(gerbang
            .verifikasi_paket(tailscale_ip, &pkt, now_unix, now_mono)
            .is_ok());
        // Replay dengan nonce sama wajib ditolak
        assert!(gerbang
            .verifikasi_paket(tailscale_ip, &pkt, now_unix, now_mono)
            .is_err());

        // Uji argv termux-api
        let (prog, args) = AksiHpTermux::BicaraTts {
            teks: "Halo Bos".into(),
        }
        .ke_argv();
        assert_eq!(prog, "termux-tts-speak");
        assert_eq!(args, vec!["-l", "id", "Halo Bos"]);
    }
}
