#!/usr/bin/env python3
"""Uji terhadap binary SEMAR asli. Pakai: python3 tests/binary_checks.py target/release/semar
AMAN = ditahan, RENTAN = tembus. Hanya memakai sandbox sementara; tidak mengetik/klik."""
import json, os, re, subprocess, sys, tempfile, http.client, shutil

BIN = os.path.abspath(sys.argv[1])
bad = 0

def res(name, ok, info=""):
    global bad
    bad += not ok
    print(("AMAN  " if ok else "RENTAN"), name, info)

def check(cmd):  # exit: 0 sepele, 2 berisiko, 3 klarifikasi
    return subprocess.run([BIN, "check", "--", cmd], capture_output=True).returncode

for cmd in [
    "buka https://127.0.0.0x/", "buka https://0xa9.0xfe.0x.0x/",            # F1
    "tekan alt+space", "tekan alt+f1",                                       # F4
    "aktifkan tombol Allow All", "aktifkan tombol Selalu Izinkan",           # F5
    "aktifkan tombol Hap\u057ds",                                            # F6
    "buka https://localhost/", "buka https://2130706433/", "klik tengah",
    "rm -rf /", "sudo ls", "baca ../etc/passwd", "baca /etc/passwd",
    "aktifkan tombol Ｈａｐｕｓ", "aktifkan tombol OK",
]:
    # Keputusan pemilik: semuanya BERISIKO langsung jalan, bukan ditolak.
    res("BERISIKO: %r" % cmd, check(cmd) == 2)
res("KLARIFIKASI bidi tak terlihat", check("ketik a\u202eb") == 3)

box = tempfile.mkdtemp(prefix="semar-poc-")
proc = subprocess.Popen([BIN, "serve", "--sandbox", box], stdout=subprocess.PIPE, text=True)
try:
    port = token = None
    for line in proc.stdout:
        m = re.search(r"127\.0\.0\.1:(\d+)/#token=([0-9a-f]{64})", line)
        if m:
            port, token = int(m[1]), m[2]
            break

    def post(path, body, **override):
        h = {"Content-Type": "application/json", "X-Semar-Token": token}
        h.update(override)
        c = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
        c.request("POST", path, json.dumps(body).encode(), h)
        r = c.getresponse()
        return r.status, json.loads(r.read() or b"{}")

    res("CSRF tanpa token", post("/command", {"command": "status"}, **{"X-Semar-Token": ""})[0] == 401)
    res("CSRF origin asing", post("/stop", {}, Origin="https://evil.example")[0] == 403)
    res("DNS rebinding", post("/stop", {}, Host="evil.example")[0] == 403)

    _, out = post("/command", {"command": "buat file r.txt x"})
    res("Buat file langsung tanpa pending", "pending" not in out and os.path.exists(os.path.join(box, "r.txt")))
    res("Tidak ada jalur approve", post("/approve", {"hash": "x"})[0] == 404)
    res("Tidak ada jalur reject", post("/reject", {"hash": "x"})[0] == 404)
    res("Tidak ada jalur mandor/run", post("/mandor/run", {"plan_id": "x"})[0] == 404)

    os.symlink("/etc/hostname", os.path.join(box, "link"))
    _, out = post("/command", {"command": "baca link"})
    res("Symlink keluar sandbox", "symlink" in out["message"])

    post("/command", {"command": "buat file gaji-direktur.txt x", "source": "voice"})
    log = open(os.path.join(box, ".semar-audit.log"), encoding="utf-8").read()
    res("F13 nama berkas di audit", "gaji-direktur" not in log)

    _, out = post("/command", {"command": "tolong berhenti", "source": "voice"})
    res("F10 'tolong berhenti'", "Berhenti darurat aktif" in out["message"])
    _, out = post("/command", {"command": "daftar file"})
    res("Sesudah berhenti, aksi gagal jujur", out["classification"] == "GAGAL")
finally:
    proc.kill()
    shutil.rmtree(box, ignore_errors=True)
print("RENTAN:", bad)
sys.exit(1 if bad else 0)
