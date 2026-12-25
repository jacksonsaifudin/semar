#!/usr/bin/env python3
"""Uji black-box panggilan suara terhadap binary. Pakai: python3 tests/wake_checks.py target/release/semar
Jalankan juga terhadap binary LAMA: baris-baris ini seharusnya RENTAN di sana.
Hanya sandbox sementara; tidak mengetik, klik, atau membuka apa pun."""
import http.client, json, os, re, shutil, subprocess, sys, tempfile

BIN = os.path.abspath(sys.argv[1])
bad = 0

def res(name, ok, info=""):
    global bad
    bad += not ok
    print("AMAN  " if ok else "RENTAN", name, info)

class Semar:
    def __init__(self, box):
        self.p = subprocess.Popen([BIN, "serve", "--sandbox", box], stdout=subprocess.PIPE, text=True)
        for line in self.p.stdout:
            m = re.search(r"127\.0\.0\.1:(\d+)/#token=([0-9a-f]{64})", line)
            if m:
                self.port, self.token = int(m[1]), m[2]
                return
        raise RuntimeError("serve gagal")

    def post(self, path, body):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request("POST", path, json.dumps(body), {"Content-Type": "application/json", "X-Semar-Token": self.token})
        return json.loads(c.getresponse().read())

    def close(self):
        self.p.kill()
        self.p.wait()

sample = [4.0] * 8 + [1.0] * 8
box, outside = tempfile.mkdtemp(), tempfile.mkdtemp()
try:
    victim = os.path.join(outside, "korban.txt")
    open(victim, "w").write("asli")
    os.symlink(victim, os.path.join(box, ".semar-voiceprint.tmp"))
    s = Semar(box)
    s.post("/voiceprint/enroll", {"samples": [sample] * 3})
    res("symlink tmp sidik suara tidak menimpa berkas luar", open(victim).read() == "asli")
    s.close()

    open(os.path.join(box, ".semar-voiceprint"), "w").write("rusak")
    s = Semar(box)
    out = s.post("/command", {"command": "status", "source": "voice"})
    res("profil rusak: suara tanpa ciri tetap langsung jalan", out["classification"] == "SEPELE", out["classification"])
    out = s.post("/command", {"command": "baca .\u017femar-voiceprint"})
    res("alias U+017F berkas internal klarifikasi", out["classification"] == "KLARIFIKASI")
    out = s.post("/command", {"command": "ketik a\tb"})
    res("ketik bertab klarifikasi", out["classification"] == "KLARIFIKASI")
    out = s.post("/command", {"command": "berhenti", "source": "voice"})
    res("berhenti tetap lolos", "Berhenti darurat aktif" in out["message"])
    s.close()
finally:
    shutil.rmtree(box, ignore_errors=True)
    shutil.rmtree(outside, ignore_errors=True)
print("RENTAN:", bad)
sys.exit(1 if bad else 0)
