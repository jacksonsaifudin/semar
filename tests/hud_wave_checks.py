#!/usr/bin/env python3
"""Regresi audit keamanan HUD: wave_summary + saran proaktif dirender
DOM (aman null/salah tipe), dan JS memanggil POST /interrupt saat
selaan suara/tombol dengan dedupe + timeout.

Butuh node. Jalankan dari akar repo:
    python3 tests/hud_wave_checks.py
"""

import subprocess
import sys

with open("src/server.rs", encoding="utf-8") as fh:
    src = fh.read()

failures = 0


def check(name, condition):
    global failures
    print(("AMAN  " if condition else "RENTAN"), name)
    if not condition:
        failures += 1


check("elemen #wave-status ada", 'id="wave-status"' in src)
check("elemen #wave-suggestion ada", 'id="wave-suggestion"' in src)
check("JSON panel memuat wave_summary", '\\"wave_summary\\"' in src)
check("JS memanggil /interrupt", "post('/interrupt'" in src or
      "'/interrupt'" in src and "reportInterrupt" in src)
check("tombol diam melaporkan selaan",
      "reportInterrupt('diam'" in src)
check("selaan suara melaporkan selaan", "reportInterrupt(text" in src)

try:
    p_start = src.index("// ---- Panel loop")
    p_end = src.index("// ---- Akhir panel loop", p_start)
    panel_js = src[p_start:p_end].replace("{{", "{").replace("}}", "}")
    i_start = src.index("// ---- Selaan suara")
    i_end = src.index("// ---- Akhir selaan suara", i_start)
    interrupt_js = src[i_start:i_end].replace("{{", "{").replace("}}", "}")
except ValueError:
    check("seksi panel + selaan bisa diekstrak", False)
    print("RENTAN: ada")
    sys.exit(1)

harness = r"""
var elements = {};
function makeEl(id) {
  return { id: id, textContent: '', listeners: {},
    addEventListener: function (ev, fn) { this.listeners[ev] = fn; } };
}
var document = { getElementById: function (id) {
  if (!elements[id]) elements[id] = makeEl(id);
  return elements[id];
} };
var posted = [];
function post(path, payload) {
  posted.push([path, payload]);
  return Promise.resolve({});
}
function render(data) {}
function fail(err) { throw err; }
function cancelDelayed() { return false; }
var speaking = false;
var speakingText = '';
var speakingRemote = false;
var speakGen = 0;
var localMode = false;
var listening = false;
var micBtn = makeEl('mic');
function stopListening() {}
var voiceStatuses = [];
function setVoiceStatus(t) { voiceStatuses.push(t); }
var sentCommands = [];
function sendVoiceCommand(t) { sentCommands.push(t); }
var cancelled = 0;
var window = { speechSynthesis: { cancel: function () { cancelled++; } } };
var tokenInput = { value: 'token-uji' };
var fetchCalls = [];
var fetchMode = 'real';
function fetch(path, opts) {
  fetchCalls.push([path, opts]);
  if (fetchMode === 'hang') {
    return new Promise(function (resolve, reject) {
      opts.signal.addEventListener('abort', function () {
        var e = new Error('aborted'); e.name = 'AbortError'; reject(e);
      });
    });
  }
  return Promise.resolve({ json: function () {
    return Promise.resolve({
      message: 'selaan_sungguhan:buka chrome',
      loop_status: { step_current: 0, step_total: 0, status: 'selesai',
                     verification: 'tidak_terverifikasi', stop_reason: '' },
      wave_summary: 'Gelombang: semantik 1 entri.\n' +
        'Saran proaktif (kartu, tampilan saja): Pengingat dekat — rapat'
    });
  } });
}
"""

checks = r"""
let failures = 0;
function check(name, condition) {
  console.log((condition ? 'AMAN  ' : 'RENTAN'), name);
  if (!condition) failures++;
}
var loop = { step_current: 1, step_total: 2, status: 'selesai',
             verification: 'lulus', stop_reason: '' };

// wave_summary + saran proaktif tampil di DOM masing-masing.
renderLoopPanel({ loop_status: loop,
  wave_summary: 'Gelombang: semantik 2 entri.\n' +
    'Saran proaktif (kartu, tampilan saja): Pengingat dekat — rapat jam 9',
  receipt: '', bridge_auth: { rejected: false } });
check('wave_summary tampil', elements['wave-status'].textContent
  .indexOf('semantik 2 entri') >= 0);
check('saran proaktif tampil terpisah',
  elements['wave-suggestion'].textContent.indexOf('rapat jam 9') >= 0);
check('saran tidak dobel di wave-status',
  elements['wave-status'].textContent.indexOf('rapat jam 9') < 0);

// Kontrak lama "wave" tetap diterima.
renderLoopPanel({ loop_status: loop, wave: 'Gelombang: lama.',
  receipt: '', bridge_auth: { rejected: false } });
check('field wave lama tetap dirender',
  elements['wave-status'].textContent.indexOf('lama') >= 0);

// null / salah tipe tidak meledak dan dinyatakan jujur.
renderLoopPanel({ loop_status: loop, wave_summary: null,
  receipt: '', bridge_auth: { rejected: false } });
check('wave null aman + fallback',
  elements['wave-status'].textContent.length > 0);
renderLoopPanel({ loop_status: loop, wave_summary: 42,
  receipt: '', bridge_auth: { rejected: false } });
check('wave angka aman + fallback',
  elements['wave-status'].textContent.indexOf('42') < 0);
renderLoopPanel({ loop_status: loop, wave_summary: { x: 1 },
  receipt: '', bridge_auth: { rejected: false } });
check('wave objek aman', elements['wave-status'].textContent.length > 0);

// Wave tampil walau loop_status tidak ada.
renderLoopPanel({ wave_summary: 'Gelombang: tanpa loop.' });
check('wave tanpa loop_status tetap tampil',
  elements['wave-status'].textContent.indexOf('tanpa loop') >= 0);

// Selaan suara: POST /interrupt, keputusan sungguhan membatalkan
// TTS dan meneruskan ucapan sebagai perintah.
speaking = true;
speakingText = 'saya membacakan laporan panjang';
var p1 = reportInterrupt('buka chrome', 0.9, 'suara', true);
var p2 = reportInterrupt('buka chrome', 0.9, 'suara', true);
check('selaan duplikat didedupe', p1 === p2);
p1.then(function () {
  check('POST /interrupt terkirim sekali',
    fetchCalls.length === 1 && fetchCalls[0][0] === '/interrupt');
  var body = JSON.parse(fetchCalls[0][1].body);
  check('payload heard+speaking+confidence',
    body.heard === 'buka chrome' &&
    body.speaking === 'saya membacakan laporan panjang' &&
    body.confidence === 0.9);
  check('TTS dibatalkan sesudah selaan sungguhan', cancelled >= 1 && !speaking);
  check('ucapan selaan diteruskan jadi perintah',
    sentCommands.indexOf('buka chrome') >= 0);
  check('panel ikut terender dari respons interrupt',
    elements['wave-suggestion'].textContent.indexOf('rapat') >= 0);

  // Timeout: fetch menggantung -> abort, tidak menggantung HUD,
  // suara tidak dimatikan paksa oleh kegagalan jaringan.
  fetchMode = 'hang';
  speaking = true;
  speakingText = 'laporan lain';
  var before = cancelled;
  return reportInterrupt('buka notepad', 0.8, 'suara', true, 30)
    .then(function (data) {
      check('timeout interrupt selesai jujur (null)', data === null);
      check('timeout tidak membatalkan TTS', cancelled === before);
    });
}).then(function () {
  console.log(failures ? 'RENTAN: ada' : 'RENTAN: 0');
  process.exit(failures ? 1 : 0);
}).catch(function (err) {
  console.log('RENTAN galat harness: ' + err.stack);
  process.exit(1);
});
"""

js = harness + panel_js + interrupt_js + checks
result = subprocess.run(["node", "-e", js], capture_output=True, text=True)
print(result.stdout + result.stderr, end="")
if result.returncode != 0:
    failures += 1

print("RENTAN: ada" if failures else "RENTAN: 0 (statis + JS)")
sys.exit(1 if failures else 0)
