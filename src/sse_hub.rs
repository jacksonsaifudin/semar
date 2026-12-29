//! Broker Server-Sent Events (SSE) Real-Time v2 (Zero-Dependency Rust).
//! Perbaikan audit:
//! - Tambahan `Condvar` + `ambil_dengan_timeout(Duration)` (0% CPU saat idle, tidak busy-spin)
//! - Menjamin minimal satu baris `data:` pada frame SSE meski payload kosong

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const MAX_ANTRIAN_KLIEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PesanSse {
    pub id: u64,
    pub event: String,
    pub data_json: String,
}

impl PesanSse {
    pub fn to_wire(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("id: {}\n", self.id));
        out.push_str(&format!(
            "event: {}\n",
            self.event.replace(['\r', '\n'], "")
        ));
        if self.data_json.is_empty() {
            out.push_str("data: {}\n");
        } else {
            for baris in self.data_json.lines() {
                out.push_str("data: ");
                out.push_str(baris);
                out.push('\n');
            }
        }
        out.push('\n');
        out
    }
}

pub fn http_sse_headers() -> &'static str {
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache, no-store\r\nConnection: keep-alive\r\nX-Content-Type-Options: nosniff\r\n\r\n"
}

pub fn sse_keepalive_frame() -> &'static str {
    ": keepalive\n\n"
}

pub fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

struct SaluranInternal {
    antrian: Mutex<VecDeque<PesanSse>>,
    sinyal: Condvar,
}

pub struct LanggananSse {
    saluran: Arc<SaluranInternal>,
}

impl LanggananSse {
    pub fn ambil_berikutnya(&self) -> Option<PesanSse> {
        self.saluran
            .antrian
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
    }

    /// Menunggu pesan baru tanpa busy-spin hingga `timeout` (cocok untuk keepalive 15 detik).
    pub fn ambil_dengan_timeout(&self, timeout: Duration) -> Option<PesanSse> {
        let mut guard = self.saluran.antrian.lock().ok()?;
        if let Some(msg) = guard.pop_front() {
            return Some(msg);
        }
        let (mut guard_after, _) = self.saluran.sinyal.wait_timeout(guard, timeout).ok()?;
        guard_after.pop_front()
    }
}

pub struct BrokerSse {
    urutan: AtomicU64,
    klien: Mutex<Vec<Arc<SaluranInternal>>>,
}

impl Default for BrokerSse {
    fn default() -> Self {
        Self::baru()
    }
}

impl BrokerSse {
    pub fn baru() -> Self {
        Self {
            urutan: AtomicU64::new(1),
            klien: Mutex::new(Vec::new()),
        }
    }

    pub fn daftar_klien(&self) -> LanggananSse {
        let saluran = Arc::new(SaluranInternal {
            antrian: Mutex::new(VecDeque::with_capacity(16)),
            sinyal: Condvar::new(),
        });
        if let Ok(mut daftar) = self.klien.lock() {
            daftar.push(Arc::clone(&saluran));
        }
        LanggananSse { saluran }
    }

    pub fn siarkan(&self, event: &str, data_json: String) -> usize {
        let id = self.urutan.fetch_add(1, Ordering::Relaxed);
        let pesan = PesanSse {
            id,
            event: event.to_string(),
            data_json,
        };
        let mut terkirim = 0usize;
        if let Ok(mut daftar) = self.klien.lock() {
            daftar.retain(|s| Arc::strong_count(s) > 1);
            for s in daftar.iter() {
                if let Ok(mut q) = s.antrian.lock() {
                    if q.len() >= MAX_ANTRIAN_KLIEN {
                        let _ = q.pop_front();
                    }
                    q.push_back(pesan.clone());
                    s.sinyal.notify_one();
                    terkirim += 1;
                }
            }
        }
        terkirim
    }

    pub fn siarkan_status_avatar(&self, state: &str, ringkasan: &str) -> usize {
        let payload = format!(
            "{{\"state\":\"{}\",\"ringkasan\":\"{}\"}}",
            escape_json(state),
            escape_json(ringkasan)
        );
        self.siarkan("avatar", payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condvar_timeout_dan_data_kosong_tetap_sah() {
        let broker = BrokerSse::baru();
        let sub = broker.daftar_klien();
        assert!(sub.ambil_dengan_timeout(Duration::from_millis(5)).is_none());

        broker.siarkan("ping", String::new());
        let msg = sub
            .ambil_dengan_timeout(Duration::from_millis(50))
            .expect("harus terima");
        assert!(msg.to_wire().contains("data: {}\n\n"));
    }
}
