#!/usr/bin/env python3
"""Regresi ucapan HUD anti-gema: mikrofon dijeda selama SEMAR
bicara + jeda pengaman sesudahnya (hanya berhenti/batalkan yang
boleh menyela), callback ucapan lama tidak boleh mematikan
keadaan bicara.

Butuh node. Jalankan dari akar repo:

    python3 tests/hud_speech_checks.py src/server.rs

Argumen path boleh dihilangkan; bawaannya src/server.rs.
"""

import re
import subprocess
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "src/server.rs"
with open(path, encoding="utf-8") as fh:
    src = fh.read()

start = src.index("function splitSpeechChunks(text) {{")
end = src.index(
    "if ('speechSynthesis' in window) {{\n"
    "  window.speechSynthesis.onvoiceschanged",
    start,
)
speak_fn = src[start:end].replace("{{", "{").replace("}}", "}")
gen_decl = re.search(r"^var speakGen.*$", src, re.M)

harness = r"""
var speaking = false, speakingRemote = false, listening = false, wakeMode = true;
var speakingText = '', lastSpeakingText = '', speakingEndedAt = 0;
var privacyOn = false;
var micAlways = true, micLocked = false;
var SPEAK_GUARD_MS = 1500;
var micRestarts = [];
function scheduleMicRestart(d) { micRestarts.push(d); }
var recognition = { stop() { listening = false; } };
function robotVoice() { return true; }
function servoBlip() {}
var speakToggle = { checked: true };
var micStarts = [];
var queue = [];
var window = { speechSynthesis: {
  cancel() {
    var old = queue; queue = [];
    old.forEach(u => setTimeout(() => u.onerror && u.onerror(), 0));
  },
  speak(u) { queue.push(u); }
} };
function SpeechSynthesisUtterance(text) { this.text = text; }
function pickIndonesianVoice() { return null; }
var avatarChunks = [], avatarChunkAt = 0, avatarChunkStart = 0;
var avatarFallbackText = '', avatarFallbackStart = 0, avatarFallbackUntil = 0;
var avatarStopped = false;
function avatarWake() {}
function ackStatus(t) {}
function startListening(fromWake) {
  if (listening) return;
  listening = true;
  micStarts.push(fromWake);
}
"""

checks = r"""
let failures = 0;
function check(name, condition) {
  console.log((condition ? 'AMAN  ' : 'RENTAN'), name);
  if (!condition) failures++;
}

// Ucapan pertama dibatalkan ucapan kedua; callback lamanya tiba
// belakangan dan tidak boleh membuka mikrofon.
speakAloud('Status aman, Bos.');
speakAloud('Aksi berisiko langsung dijalankan, Bos.');
setTimeout(() => {
  check('masih bicara sesudah callback lama', speaking === true);
  check('mikrofon dijeda selama bicara', listening === false);
  check('mikrofon tidak dibuka saat bicara', micStarts.length === 0);
  check('potongan ucapan baru masih antre', queue.length >= 1);

  // Selesaikan ucapan baru: keadaan bicara mati, mikrofon
  // dengar-terus tetap hidup tanpa dibuka ulang.
  const current = queue; queue = [];
  current.forEach(u => u.onend && u.onend());
  check('selesai bicara mematikan keadaan bicara', speaking === false);
  check('mikrofon dibuka lagi sesudah jeda pengaman',
        micRestarts.length === 1 && micRestarts[0] >= 1500);

  // Teks tanpa potongan ucapan tetap menghidupkan lagi
  // dengar-terus, bukan meninggalkannya mati.
  listening = false; micStarts = [];
  speakAloud('   ');
  check('teks kosong tidak meninggalkan keadaan bicara',
        speaking === false);
  check('teks kosong membuka lagi mikrofon dengar-terus',
        micStarts.length === 1);

  console.log(failures ? 'RENTAN: ada' : 'RENTAN: 0');
  process.exit(failures ? 1 : 0);
}, 20);
"""

js = (gen_decl.group(0) if gen_decl else "") + harness + speak_fn + checks
result = subprocess.run(["node", "-e", js], capture_output=True, text=True)
print(result.stdout + result.stderr, end="")
sys.exit(result.returncode)
