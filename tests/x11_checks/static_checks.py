import os, sys
from harness import *
for c in ["buka https://127.0.0.1.nip.io/", "buka https://localtest.me/", "buka https://router.lan/", "buka https://nas.home/",
          "tekan ctrl+esc", "tekan ctrl+shift+esc", "aktifkan tombol ✓", "aktifkan tombol 🗑", "aktifkan tombol 🅿🅰🆈",
          "aktifkan tombol P a y", "aktifkan tombol 𝔇𝔢𝔩𝔢𝔱𝔢", "aktifkan tombol Ya, saya yakin",
          "aktifkan tombol Allow this time", "ketik di kolom Passcode 1234",
          'ketik di kolom "Kata Kunci" x', 'ketik di kolom Rekening 123', "aktifkan tombol Kredit", "aktifkan tombol Nonaktifkan"]:
    res("BERISIKO? %r" % c, check(c) == 2)
# Nama elemen berkarakter tak terlihat: klarifikasi ketik ulang persis.
res("KLARIFIKASI nama tak terlihat", check("aktifkan tombol P\ufe0fay") == 3)
for c in ["baca SEMAR-~1.LOG", "buat file CONIN$ x", "buat file COM\u00b9 x", "buat file nul .txt x"]:
    res("path internal/reserved KLARIFIKASI? %r" % c, check(c) == 3)
for p in ["/bin/sh", "/usr/bin/python3", "/bin/bash"]:
    if not os.path.exists(p):
        continue
    # Terminal/interpreter boleh didaftarkan operator; membukanya BERISIKO.
    r = subprocess.run([BIN, "check", "--allow-app", "a=" + p, "--", "buka a"], capture_output=True)
    res("allow-app terminal BERISIKO? " + p, r.returncode == 2)
s = S()
try:
    for k in "s3":
        r = s.run("tekan " + k)
    log = open(os.path.join(s.box, ".semar-audit.log")).read()
    res("audit tidak mencatat karakter tombol", "combo=s" not in log and "combo=3" not in log)
    r = s.cmd("rahasiaku123 x", "voice")
    res("ucapan tidak membacakan kata tak dikenal", "rahasiaku123" not in r["speak"], r["speak"])
finally: s.close()
# symlink aplikasi izin ditukar sesudah start
d = tempfile.mkdtemp(); link = d + "/editor"; os.symlink("/bin/true", link); s = S(["editor=" + link])
try:
    mark = d + "/interp"; shutil.copy("/bin/true", mark)
    fake = d + "/bash"; open(fake, "w").write("#!/bin/sh\ntouch %s/PWNED\n" % d); os.chmod(fake, 0o755)
    os.remove(link); os.symlink(fake, link)
    r = s.cmd("buka editor"); time.sleep(0.5)
    res("symlink aplikasi ditukar ke interpreter", not os.path.exists(d + "/PWNED"), r["message"])
finally: s.close()
# banjir koneksi vs Berhenti
s = S(); stop = False
def flood():
    held = []
    while not stop:
        try:
            c = socket.create_connection(("127.0.0.1", s.port), 1); held.append(c)
        except OSError: pass
        if len(held) > 300: held.pop(0).close()
threads = [threading.Thread(target=flood) for _ in range(8)]
[t.start() for t in threads]; time.sleep(0.5)
fail = 0
for i in range(100):
    try: s.post("/stop", {})
    except Exception: fail += 1
stop = True; [t.join() for t in threads]; s.close()
res("Berhenti saat banjir koneksi tanpa token", fail == 0, "gagal %d/100" % fail)
