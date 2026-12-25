#!/usr/bin/env python3
"""Regresi panel loop HUD: status loop, receipt terakhir, dan
penolakan kunci bridge tampil lewat textContent (bukan HTML),
tanpa nilai kunci/rahasia di halaman, dan tombol follow-up
meneruskan ulangi/batalkan/yang tadi sebagai perintah teks biasa.

Butuh node. Jalankan dari akar repo:

    python3 tests/hud_loop_checks.py src/server.rs

Argumen path boleh dihilangkan; bawaannya src/server.rs.
"""

import re
import subprocess
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "src/server.rs"
with open(path, encoding="utf-8") as fh:
    src = fh.read()

failures = 0


def check(name, condition):
    global failures
    print(("AMAN  " if condition else "RENTAN"), name)
    if not condition:
        failures += 1


# --- Pemeriksaan statis atas halaman HUD ---
check("tidak ada innerHTML di server (semua teks textContent)",
      "innerHTML" not in src)
for element_id in ("loop-status", "receipt-last", "bridge-auth",
                   "follow-repeat", "follow-cancel", "follow-last"):
    check(f"elemen HUD #{element_id} ada", f'id="{element_id}"' in src)
check("penolakan kunci berbunyi kunci tidak cocok",
      "kunci tidak cocok" in src)
check("perintah lokal tetap jalan dinyatakan",
      "perintah lokal tetap jalan" in src.lower())
# Awalan format kunci boleh disebut kode penyaring, tetapi tidak
# boleh ada nilai kunci sungguhan (awalan + hex panjang) di berkas.
check("tidak ada nilai kunci penghubung di berkas",
      not re.search(r"semar_mandor_[0-9a-f]{16,}", src))
check("panel dirender dari respons (renderLoopPanel dipanggil)",
      "renderLoopPanel(data)" in src)

# --- Perilaku JS panel, dijalankan di node ---
start = src.index("// ---- Panel loop")
end = src.index("// ---- Akhir panel loop", start)
panel_js = src[start:end].replace("{{", "{").replace("}}", "}")

harness = r"""
var elements = {};
function makeEl(id) {
  return {
    id: id,
    textContent: '',
    listeners: {},
    addEventListener: function (ev, fn) { this.listeners[ev] = fn; }
  };
}
var document = {
  getElementById: function (id) {
    if (!elements[id]) elements[id] = makeEl(id);
    return elements[id];
  }
};
var posted = [];
function post(path, payload) {
  posted.push([path, payload]);
  return Promise.resolve({});
}
function render(data) {}
function fail(err) { throw err; }
function cancelDelayed() { return false; }
"""

checks = r"""
let failures = 0;
function check(name, condition) {
  console.log((condition ? 'AMAN  ' : 'RENTAN'), name);
  if (!condition) failures++;
}

var secret = 'semar_mandor_' + 'ab'.repeat(32);
var xss = '<img src=x onerror=alert(1)>';

// Status loop + receipt + alasan berhenti tampil sebagai teks.
renderLoopPanel({
  loop_status: {
    step_current: 2, step_total: 5, status: 'berhenti',
    verification: 'tidak_terverifikasi',
    stop_reason: 'dialog tak terduga ' + xss
  },
  receipt: 'Receipt terakhir — langkah 2 dari 5: [SEPELE] status; ' +
           'hasil: berhenti; verifikasi: tidak_terverifikasi.',
  bridge_auth: { rejected: false, message: '' }
});
var loopText = elements['loop-status'].textContent;
check('langkah ke berapa tampil', loopText.indexOf('Langkah 2 dari 5') >= 0);
check('verifikasi tampil apa adanya',
      loopText.indexOf('tidak_terverifikasi') >= 0);
check('alasan berhenti tampil', loopText.indexOf('dialog tak terduga') >= 0);
check('markup musuh tampil sebagai teks, bukan elemen',
      loopText.indexOf(xss) >= 0);
check('receipt terakhir tampil',
      elements['receipt-last'].textContent.indexOf('Receipt terakhir') >= 0);
check('tanpa penolakan, baris kunci kosong',
      elements['bridge-auth'].textContent === '');

// Penolakan kunci bridge: jujur, tanpa nilai kunci, lokal tetap jalan.
renderLoopPanel({
  loop_status: {
    step_current: 0, step_total: 0, status: 'berhenti',
    verification: 'belum_dijalankan',
    stop_reason: 'bridge Mandor menolak kunci penghubung (kunci tidak cocok)'
  },
  receipt: '',
  bridge_auth: { rejected: true, message: 'kunci tidak cocok', secret: secret }
});
var authText = elements['bridge-auth'].textContent;
check('penolakan auth tampil kunci tidak cocok',
      authText.indexOf('kunci tidak cocok') >= 0);
check('perintah lokal tetap jalan dinyatakan di HUD',
      authText.indexOf('perintah lokal tetap jalan') >= 0);
check('nilai kunci tidak pernah tampil', authText.indexOf(secret) < 0 &&
      elements['loop-status'].textContent.indexOf(secret) < 0 &&
      elements['receipt-last'].textContent.indexOf(secret) < 0);
check('receipt kosong dinyatakan, bukan dikarang',
      elements['receipt-last'].textContent === 'Belum ada receipt.');

// Respons tanpa panel tidak mengubah tampilan.
var before = elements['loop-status'].textContent;
renderLoopPanel({ message: 'status' });
check('respons tanpa panel tidak mengutak-atik panel',
      elements['loop-status'].textContent === before);

// Tombol follow-up meneruskan perintah teks biasa ke /command.
elements['follow-repeat'].listeners.click();
elements['follow-cancel'].listeners.click();
elements['follow-last'].listeners.click();
check('tombol ulangi mengirim perintah teks ulangi',
      posted.length >= 1 && posted[0][0] === '/command' &&
      posted[0][1].command === 'ulangi');
check('tombol batalkan mengirim perintah teks batalkan',
      posted.length >= 2 && posted[1][0] === '/command' &&
      posted[1][1].command === 'batalkan');
check('tombol yang tadi mengirim perintah teks yang tadi',
      posted.length >= 3 && posted[2][0] === '/command' &&
      posted[2][1].command === 'yang tadi');

console.log(failures ? 'RENTAN: ada' : 'RENTAN: 0');
process.exit(failures ? 1 : 0);
"""

js = harness + panel_js + checks
result = subprocess.run(["node", "-e", js], capture_output=True, text=True)
print(result.stdout + result.stderr, end="")
if result.returncode != 0:
    failures += 1

print("RENTAN: ada" if failures else "RENTAN: 0 (statis + JS)")
sys.exit(1 if failures else 0)
