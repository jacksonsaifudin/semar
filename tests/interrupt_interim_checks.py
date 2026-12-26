#!/usr/bin/env python3
"""Regresi selaan suara HUD: transkrip sementara (interim) boleh
menghentikan ucapan SEMAR tetapi tidak pernah dieksekusi sebagai
perintah; transkrip final dieksekusi tepat sekali; frasa kendali
bicara ("stop bicara", "diam", ...) menghentikan ucapan tanpa
menjadi perintah mesin; negasi ("jangan berhenti dulu") tidak
menghentikan ucapan; perintah mesin sungguhan ("stop musik")
tetap diteruskan dan "berhenti darurat" tetap jalur darurat.

JavaScript diambil persis dari src/server.rs (seksi selaan suara,
pengenal suara, dan pembantu panggilan/darurat) lalu dijalankan
di node dengan fetch yang keputusannya dikendalikan tes, supaya
balapan interim/final dan balasan /interrupt yang terlambat bisa
dibuktikan, bukan ditebak.

Butuh node. Jalankan dari akar repo:
    python3 tests/interrupt_interim_checks.py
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


# --- Pemeriksaan statis tanda tangan + pemanggil ---
check("reportInterrupt menerima flag isFinal",
      "function reportInterrupt(heard, confidence, source, isFinal" in src)
check("onresult meneruskan result.isFinal ke reportInterrupt",
      "reportInterrupt(text, result[0].confidence, 'suara', result.isFinal)"
      in src)
check("tombol diam melaporkan selaan final",
      src.count("reportInterrupt('diam', 1, 'tombol', true)") >= 2)
check("kirim perintah dari selaan hanya untuk final",
      "isFinal === true" in src)


def extract(start_marker, end_marker):
    start = src.index(start_marker)
    end = src.index(end_marker, start)
    return src[start:end].replace("{{", "{").replace("}}", "}")


try:
    interrupt_js = extract("// ---- Selaan suara", "// ---- Akhir selaan suara")
    urgent_js = extract("function isUrgent(text)", "// Panggilan Semar vs")
    wake_js = src[src.index("var WAKE_COMMAND_WORDS"):
                  src.index("function sendVoiceCommand")]
    wake_js = wake_js.replace("{wake_words}", "'buka','ketik','putar'")
    wake_js = wake_js.replace("{{", "{").replace("}}", "}")
    recognition_js = extract("function buildRecognition()",
                             "\nfunction startListening")
except ValueError:
    check("seksi selaan + pengenal suara bisa diekstrak", False)
    print("RENTAN: ada")
    sys.exit(1)

harness = r"""
var speaking = false;
var speakingRemote = false;
var speakGen = 0;
var lastSpeakingText = '';
var speakingEndedAt = 0;
var localMode = false;
var listening = false;
var wakeMode = false;
var wakeArmedUntil = 0;
var micLocked = false;
var stopEpoch = 0;
var pttHeld = false;
var pttDownAt = 0;
var voiceStatuses = [];
function setVoiceStatus(t) { voiceStatuses.push(t); }
var sentCommands = [];
function sendVoiceCommand(t) { sentCommands.push(t); }
function takeFeatures() { return null; }
function renderLoopPanel(data) {}
var cancelled = 0;
var window = { speechSynthesis: { cancel: function () { cancelled++; } } };
var tokenInput = { value: 'token-uji' };
var fetchCalls = [];
var fetchMode = 'deferred';
function fetch(path, opts) {
  var call = { path: path, opts: opts, body: JSON.parse(opts.body) };
  fetchCalls.push(call);
  if (fetchMode === 'hang') {
    return new Promise(function (resolve, reject) {
      opts.signal.addEventListener('abort', function () {
        var e = new Error('aborted'); e.name = 'AbortError'; reject(e);
      });
    });
  }
  return new Promise(function (resolve) { call.resolve = resolve; });
}
function resolveFetch(i, decision) {
  fetchCalls[i].resolve({ json: function () {
    return Promise.resolve({ message: decision });
  } });
}
var recognitions = [];
function RecognitionCtor() { recognitions.push(this); }
function flush() {
  return new Promise(function (r) { setTimeout(r, 0); })
    .then(function () { return new Promise(function (r) { setTimeout(r, 0); }); });
}
function resetState() {
  speaking = true;
  speakingText = 'saya membacakan laporan yang panjang';
  cancelled = 0;
  sentCommands = [];
  fetchCalls = [];
  fetchMode = 'deferred';
  interruptInFlight = null;
  interruptKey = '';
  interruptSettledAt = 0;
  wakeMode = false;
  wakeArmedUntil = 0;
  micLocked = false;
  voiceStatuses = [];
}
function resultOf(text, isFinal, confidence) {
  var r = [{ transcript: text,
             confidence: (confidence == null ? 0.9 : confidence) }];
  r.isFinal = isFinal;
  return r;
}
function fireResult(rec, results) {
  rec.onresult({ resultIndex: 0, results: results });
}
"""

checks = r"""
let failures = 0;
function check(name, condition) {
  console.log((condition ? 'AMAN  ' : 'RENTAN'), name);
  if (!condition) failures++;
}

(async function () {
  // 1. PoC inti: interim selaan sungguhan menghentikan TTS tetapi
  // TIDAK dieksekusi terpotong.
  resetState();
  var p = reportInterrupt('buka notepad lalu', 0.7, 'suara', false);
  check('interim dilaporkan ke /interrupt', fetchCalls.length === 1);
  resolveFetch(0, 'selaan_sungguhan:buka notepad lalu');
  await p; await flush();
  check('interim sungguhan menghentikan TTS', cancelled === 1 && !speaking);
  check('interim TIDAK dieksekusi sebagai perintah',
        sentCommands.length === 0);

  // 2. Final dengan teks sama sesudah interim (masih dalam jendela
  // dedupe 250 ms, SEMAR bicara lagi dengan teks sama): kunci
  // dedupe tidak boleh menelan final; final jalan tepat sekali.
  speaking = true;
  speakingText = 'saya membacakan laporan yang panjang';
  var pf = reportInterrupt('buka notepad lalu', 0.9, 'suara', true);
  check('final teks sama tidak tertelan dedupe interim',
        fetchCalls.length === 2);
  if (fetchCalls.length === 2) {
    resolveFetch(1, 'selaan_sungguhan:buka notepad lalu');
  }
  await pf; await flush();
  check('final teks sama dieksekusi tepat sekali',
        sentCommands.length === 1 &&
        sentCommands[0] === 'buka notepad lalu');

  // 3. Final+final duplikat saat in-flight dan sesudah settle
  // (<250 ms): satu fetch, satu eksekusi.
  resetState();
  var d1 = reportInterrupt('buka chrome', 0.9, 'suara', true);
  var d2 = reportInterrupt('buka chrome', 0.9, 'suara', true);
  check('final duplikat in-flight didedupe', fetchCalls.length === 1);
  resolveFetch(0, 'selaan_sungguhan:buka chrome');
  await Promise.all([d1, d2]); await flush();
  speaking = true;
  speakingText = 'saya membacakan laporan yang panjang';
  await reportInterrupt('buka chrome', 0.9, 'suara', true);
  await flush();
  check('final duplikat sesudah settle tidak dobel',
        fetchCalls.length === 1 && sentCommands.length === 1);

  // 4a. Interim+final in-flight, final selesai duluan: eksekusi
  // sekali; balasan interim terlambat tidak mengeksekusi dan
  // tidak membatalkan TTS kedua kali.
  resetState();
  var i4 = reportInterrupt('buka notepad lalu', 0.7, 'suara', false);
  var f4 = reportInterrupt('buka notepad lalu ketik halo', 0.9, 'suara', true);
  check('interim+final in-flight dua laporan', fetchCalls.length === 2);
  resolveFetch(1, 'selaan_sungguhan:buka notepad lalu ketik halo');
  await f4; await flush();
  resolveFetch(0, 'selaan_sungguhan:buka notepad lalu');
  await i4; await flush();
  check('final duluan: eksekusi tepat sekali utuh',
        sentCommands.length === 1 &&
        sentCommands[0] === 'buka notepad lalu ketik halo');
  check('balasan interim terlambat tidak membatalkan lagi',
        cancelled === 1);

  // 4b. Interim selesai duluan (TTS berhenti), final menyusul:
  // final tetap dieksekusi sekali, TTS tidak dibatalkan dua kali.
  resetState();
  var i5 = reportInterrupt('buka notepad lalu', 0.7, 'suara', false);
  var f5 = reportInterrupt('buka notepad lalu ketik halo', 0.9, 'suara', true);
  resolveFetch(0, 'selaan_sungguhan:buka notepad lalu');
  await i5; await flush();
  check('interim duluan: belum ada eksekusi', sentCommands.length === 0);
  resolveFetch(1, 'selaan_sungguhan:buka notepad lalu ketik halo');
  await f5; await flush();
  check('final sesudah interim dieksekusi sekali',
        sentCommands.length === 1 &&
        sentCommands[0] === 'buka notepad lalu ketik halo');
  check('TTS dibatalkan tepat sekali', cancelled === 1);

  // 5. Frasa kendali bicara final: TTS berhenti, bukan perintah.
  var speechControl = ['stop bicara', 'berhenti bicara', 'diam',
    'diam dulu', 'tolong diam', 'semar diam', 'berhenti ngomong',
    'jangan bicara dulu', 'stop talking', 'stop speaking',
    'be quiet', 'quiet please', 'shut up', 'cukup', 'tunggu dulu',
    'setop bicara', 'diam sebentar', 'sudah cukup',
    'hold on', 'hang on', 'sebentar dulu', 'jangan ngomong',
    'diam dong', 'stop bicara sekarang', 'stop bicara lalu',
    'berhenti bicara sebentar', 'please stop talking now'];
  for (var s = 0; s < speechControl.length; s++) {
    resetState();
    var ps = reportInterrupt(speechControl[s], 0.95, 'suara', true);
    if (fetchCalls.length === 1) {
      resolveFetch(0, 'selaan_sungguhan:' + speechControl[s]);
    }
    await ps; await flush();
    check('kendali bicara bukan perintah: "' + speechControl[s] + '"',
          sentCommands.length === 0 && cancelled === 1 && !speaking);
  }

  // 6. Perintah mesin sungguhan final tetap diteruskan.
  var engineCommands = ['stop musik', 'berhenti putar musik',
    'stop the music', 'berhenti putar video', 'stop timer',
    'buka chrome'];
  for (var e = 0; e < engineCommands.length; e++) {
    resetState();
    var pe = reportInterrupt(engineCommands[e], 0.95, 'suara', true);
    if (fetchCalls.length === 1) {
      resolveFetch(0, 'selaan_sungguhan:' + engineCommands[e]);
    }
    await pe; await flush();
    check('perintah mesin diteruskan: "' + engineCommands[e] + '"',
          sentCommands.length === 1 &&
          sentCommands[0] === engineCommands[e]);
  }

  // 7. Negasi berhenti: TTS tidak berhenti, tidak ada perintah.
  var negations = ['jangan berhenti dulu', 'jangan berhenti',
    'jangan stop dulu', 'jangan diam', "don't stop", 'do not stop',
    'do not stop talking', 'terus bicara', 'lanjutkan bicara',
    'keep talking', 'tolong jangan berhenti dulu'];
  for (var n = 0; n < negations.length; n++) {
    resetState();
    var pn = reportInterrupt(negations[n], 0.95, 'suara', true);
    if (fetchCalls.length === 1) {
      resolveFetch(0, 'selaan_palsu:lanjutkan:laporan');
    }
    await pn; await flush();
    check('negasi tidak menghentikan TTS: "' + negations[n] + '"',
          speaking === true && cancelled === 0 &&
          sentCommands.length === 0 && fetchCalls.length === 0);
  }
  // Negasi interim juga tidak menghentikan.
  resetState();
  var pni = reportInterrupt('jangan berhenti dulu', 0.8, 'suara', false);
  if (fetchCalls.length === 1) {
    resolveFetch(0, 'selaan_palsu:lanjutkan:laporan');
  }
  await pni; await flush();
  check('negasi interim tidak menghentikan TTS',
        speaking === true && cancelled === 0 && sentCommands.length === 0);

  // 8. Selaan palsu / gema / tahan verifikasi: final maupun
  // interim tidak membatalkan TTS dan tidak mengeksekusi.
  var softDecisions = ['selaan_palsu:lanjutkan:laporan',
    'gema_diabaikan', 'tahan_verifikasi:123'];
  for (var d = 0; d < softDecisions.length; d++) {
    for (var fin = 0; fin <= 1; fin++) {
      resetState();
      var pd = reportInterrupt('iya iya', 0.6, 'suara', fin === 1);
      resolveFetch(0, softDecisions[d]);
      await pd; await flush();
      check('keputusan lunak ' + softDecisions[d] +
            (fin ? ' final' : ' interim') + ' aman',
            speaking === true && cancelled === 0 &&
            sentCommands.length === 0);
    }
  }

  // 9. Timeout final: tidak menggantung, TTS tidak dimatikan
  // paksa, perintah tidak dieksekusi dari kegagalan jaringan.
  resetState();
  fetchMode = 'hang';
  var pt = reportInterrupt('buka chrome', 0.9, 'suara', true, 30);
  var timeoutData = await pt; await flush();
  check('timeout final selesai jujur (null)', timeoutData === null);
  check('timeout tidak membatalkan TTS / mengeksekusi',
        cancelled === 0 && sentCommands.length === 0 && speaking);

  // 10. Balasan terlambat sesudah ucapan baru mulai: tidak
  // membatalkan ucapan baru; final tetap dieksekusi sekali.
  resetState();
  var p10 = reportInterrupt('buka chrome', 0.9, 'suara', true);
  speakingText = 'ucapan baru yang lain';
  speaking = true;
  resolveFetch(0, 'selaan_sungguhan:buka chrome');
  await p10; await flush();
  check('balasan terlambat tidak membatalkan ucapan baru',
        cancelled === 0 && speaking === true &&
        speakingText === 'ucapan baru yang lain');
  check('final terlambat tetap dieksekusi sekali',
        sentCommands.length === 1);

  // 11. Tombol diam: membatalkan TTS, tidak pernah perintah.
  resetState();
  var p11 = reportInterrupt('diam', 1, 'tombol', true);
  resolveFetch(0, 'selaan_sungguhan:diam');
  await p11; await flush();
  check('tombol diam membatalkan tanpa perintah',
        cancelled === 1 && sentCommands.length === 0);

  // 12. Interim darurat: TTS berhenti, belum dieksekusi
  // (final darurat yang mengeksekusi lewat jalur onresult).
  resetState();
  var p12 = reportInterrupt('berhenti darurat', 0.95, 'suara', false);
  resolveFetch(0, 'selaan_sungguhan:berhenti darurat');
  await p12; await flush();
  check('interim darurat menghentikan TTS tanpa eksekusi',
        cancelled === 1 && sentCommands.length === 0);

  // ---- Jalur onresult utuh ----
  var rec = buildRecognition();

  // 13. Interim menghentikan TTS, final masuk jalur normal:
  // final utuh dieksekusi sekali walau mode dengar-terus tanpa
  // panggilan "Semar" (selaan sungguhan membuka gerbang).
  resetState();
  wakeMode = true;
  wakeArmedUntil = 0;
  fireResult(rec, [resultOf('buka notepad lalu', false, 0.7)]);
  check('onresult interim dilaporkan', fetchCalls.length === 1);
  resolveFetch(0, 'selaan_sungguhan:buka notepad lalu');
  await flush();
  check('onresult interim tidak dieksekusi', sentCommands.length === 0);
  fireResult(rec, [resultOf('buka notepad lalu ketik halo', true)]);
  await flush();
  check('final sesudah selaan interim dieksekusi utuh sekali',
        sentCommands.length === 1 &&
        sentCommands[0] === 'buka notepad lalu ketik halo');

  // 14. Interim+final dalam satu event: eksekusi tepat sekali.
  resetState();
  fireResult(rec, [resultOf('buka chrome', false, 0.7),
                   resultOf('buka chrome', true)]);
  for (var q = 0; q < fetchCalls.length; q++) {
    resolveFetch(q, 'selaan_sungguhan:buka chrome');
  }
  await flush();
  check('interim+final satu event eksekusi sekali',
        sentCommands.length === 1 && sentCommands[0] === 'buka chrome');

  // 15. Final tiba saat laporan interim masih in-flight
  // (event terpisah): final utuh sekali, TTS batal sekali.
  resetState();
  fireResult(rec, [resultOf('buka notepad lalu', false, 0.7)]);
  fireResult(rec, [resultOf('buka notepad lalu ketik halo', true)]);
  check('final saat interim in-flight tetap dilaporkan',
        fetchCalls.length === 2);
  resolveFetch(0, 'selaan_sungguhan:buka notepad lalu');
  await flush();
  if (fetchCalls.length === 2) {
    resolveFetch(1, 'selaan_sungguhan:buka notepad lalu ketik halo');
  }
  await flush();
  check('final in-flight dieksekusi utuh sekali',
        sentCommands.length === 1 &&
        sentCommands[0] === 'buka notepad lalu ketik halo');
  check('TTS batal tepat sekali (in-flight)', cancelled === 1);

  // 16. Final kendali bicara saat SEMAR bicara: TTS berhenti,
  // bukan perintah mesin / bukan darurat.
  var onresultControl = ['stop bicara', 'berhenti bicara', 'diam'];
  for (var c = 0; c < onresultControl.length; c++) {
    resetState();
    fireResult(rec, [resultOf(onresultControl[c], true)]);
    for (var q2 = 0; q2 < fetchCalls.length; q2++) {
      resolveFetch(q2, 'selaan_sungguhan:' + onresultControl[c]);
    }
    await flush();
    check('onresult kendali bicara: "' + onresultControl[c] + '"',
          sentCommands.length === 0 && cancelled >= 1 && !speaking);
  }

  // 17. Final kendali bicara saat tidak bicara: tidak menjadi
  // perintah darurat mesin.
  resetState();
  speaking = false;
  speakingText = '';
  fireResult(rec, [resultOf('stop bicara', true)]);
  await flush();
  check('stop bicara saat diam bukan perintah mesin',
        sentCommands.length === 0);

  // 18. Negasi final saat bicara: TTS lanjut, tanpa perintah.
  resetState();
  fireResult(rec, [resultOf('jangan berhenti dulu', true)]);
  for (var q3 = 0; q3 < fetchCalls.length; q3++) {
    resolveFetch(q3, 'selaan_palsu:lanjutkan:laporan');
  }
  await flush();
  check('onresult negasi: TTS lanjut tanpa perintah',
        speaking === true && cancelled === 0 &&
        sentCommands.length === 0);

  // 19. Berhenti darurat final saat bicara: tetap terkirim
  // sekali dan ucapan SEMAR dibatalkan.
  resetState();
  fireResult(rec, [resultOf('berhenti darurat', true)]);
  await flush();
  check('berhenti darurat final terkirim sekali',
        sentCommands.length === 1 &&
        sentCommands[0] === 'berhenti darurat');
  check('berhenti darurat membatalkan ucapan SEMAR', cancelled >= 1);

  // 20. Stop musik final saat bicara: perintah mesin tetap jalan.
  resetState();
  fireResult(rec, [resultOf('stop musik', true)]);
  for (var q4 = 0; q4 < fetchCalls.length; q4++) {
    resolveFetch(q4, 'selaan_sungguhan:stop musik');
  }
  await flush();
  check('stop musik final diteruskan ke mesin',
        sentCommands.length === 1 && sentCommands[0] === 'stop musik');

  // 21. Duplikat final lewat onresult: sekali saja.
  resetState();
  fireResult(rec, [resultOf('buka chrome', true)]);
  fireResult(rec, [resultOf('buka chrome', true)]);
  for (var q5 = 0; q5 < fetchCalls.length; q5++) {
    resolveFetch(q5, 'selaan_sungguhan:buka chrome');
  }
  await flush();
  check('duplikat final onresult eksekusi sekali',
        sentCommands.length === 1);


  // 22. Majemuk kendali bicara + perintah saat bicara: TTS
  // berhenti, hanya sisa perintah yang ke mesin (bukan darurat).
  resetState();
  fireResult(rec, [resultOf('stop bicara lalu buka chrome', true)]);
  for (var q6 = 0; q6 < fetchCalls.length; q6++) {
    resolveFetch(q6, 'selaan_sungguhan:stop bicara lalu buka chrome');
  }
  await flush();
  check('majemuk stop bicara lalu perintah: sisa saja terkirim',
        sentCommands.length === 1 && sentCommands[0] === 'buka chrome' &&
        cancelled >= 1 && !speaking);

  // 23. Majemuk negasi + perintah saat bicara: TTS lanjut,
  // sisa perintah tetap jalan.
  resetState();
  fireResult(rec, [resultOf('jangan berhenti dulu, buka chrome', true)]);
  await flush();
  check('majemuk negasi: TTS lanjut, sisa perintah jalan',
        speaking === true && cancelled === 0 &&
        sentCommands.length === 1 && sentCommands[0] === 'buka chrome');

  // 24. Majemuk kendali darurat-forma saat tidak bicara: sisa
  // perintah saja, bukan berhenti darurat.
  resetState();
  speaking = false;
  speakingText = '';
  fireResult(rec, [resultOf('stop bicara lalu buka chrome', true)]);
  await flush();
  check('majemuk stop bicara saat diam: sisa saja terkirim',
        sentCommands.length === 1 && sentCommands[0] === 'buka chrome');

  // 25. Final kendali murni membatalkan TTS seketika (tidak
  // menunggu server); balasan gema terlambat tidak menghidupkan
  // lagi dan tidak mengeksekusi.
  resetState();
  var p25 = reportInterrupt('stop bicara', 0.95, 'suara', true);
  check('final stop bicara membatalkan TTS seketika',
        cancelled === 1 && !speaking);
  resolveFetch(0, 'gema_diabaikan');
  await p25; await flush();
  check('balasan gema tidak menghidupkan/mengeksekusi',
        !speaking && sentCommands.length === 0);

  // 26. Balasan terlambat sesudah berhenti darurat manual
  // (epoch berganti + mik terkunci): tanpa efek samping.
  resetState();
  var p26 = reportInterrupt('buka chrome', 0.9, 'suara', true);
  stopEpoch++;
  micLocked = true;
  speaking = false;
  speakingText = '';
  resolveFetch(0, 'selaan_sungguhan:buka chrome');
  await p26; await flush();
  check('balasan sesudah darurat manual tanpa efek',
        cancelled === 0 && sentCommands.length === 0 &&
        wakeArmedUntil === 0);
  stopEpoch = 0;
  micLocked = false;

  console.log(failures ? 'RENTAN: ada' : 'RENTAN: 0');
  process.exit(failures ? 1 : 0);
})().catch(function (err) {
  console.log('RENTAN galat harness: ' + err.stack);
  process.exit(1);
});
"""

js = harness + interrupt_js + urgent_js + wake_js + recognition_js + checks
result = subprocess.run(["node", "-e", js], capture_output=True, text=True)
print(result.stdout + result.stderr, end="")
if result.returncode != 0:
    failures += 1

print("RENTAN: ada" if failures else "RENTAN: 0 (statis + JS)")
sys.exit(1 if failures else 0)
