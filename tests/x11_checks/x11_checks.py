import os, sys
from harness import *
env = os.environ
def sh(*a): return subprocess.run(a, capture_output=True, text=True).stdout.strip()
def bg(*a): return subprocess.Popen(a, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
procs = []
def window(name, cls, pos, out, exe="xterm", title=None):
    p = bg(exe, "-class", cls, "-name", name, "-T", title or name, "-geometry", "60x15+%d+%d" % pos, "-e", "sh", "-c", "stty raw -echo; exec cat > " + out)
    procs.append(p)
    for _ in range(100):
        ids = sh("xdotool", "search", "--sync", "--onlyvisible", "--name", "^%s$" % re.escape(title or name)).split()
        if ids: break
    time.sleep(0.6); return ids[0]
def focus(w): sh("xdotool", "windowactivate", "--sync", w); time.sleep(0.2)
def read(f): return open(f, errors="replace").read() if os.path.exists(f) else ""
d = tempfile.mkdtemp(); s = S()
# Jendela "tujuan" pengganti aplikasi biasa: proses yang hanya merekam ketikan.
# Aplikasi biasa pengganti: xev (tidak memegang pty), mencatat tombol dan klik.
def app(cls, title, geo, out):
    procs.append(subprocess.Popen(["stdbuf","-oL","xev","-name",title,"-geometry",geo], stdout=open(out,"w")))
    w = sh("xdotool", "search", "--sync", "--onlyvisible", "--name", "^%s$" % re.escape(title)).split()[0]
    sh("xdotool","set_window","--classname",cls,"--class",cls,w); time.sleep(0.5); return w
def got(f):
    t = read(f); keys = "".join(re.findall(r'XLookupString gives \d+ bytes: \([0-9a-f ]+\) "(.)"\n(?:    XmbLookup|)', "\n".join(
        blk for blk in t.split("\n\n") if blk.startswith("KeyPress"))))
    return keys + "".join("[klik%s]" % n for blk in t.split("\n\n") if blk.startswith("ButtonPress") for n in re.findall(r"button (\d)", blk))
try:
    # 1 HUD di Edge multi-tab
    f = d + "/hud"; w = app("msedge", "SEMAR and 1 more page - Personal - Microsoft Edge", "300x200+0+0", f); focus(w)
    r = s.run("ketik bocor"); time.sleep(0.5)
    res("ketik ke HUD Edge multi-tab", "bocor" not in got(f), r["message"])
    # 2 Ptyxis / Yakuake
    for i, cls in enumerate(["org.gnome.Ptyxis", "org.kde.yakuake", "jetbrains-idea"]):
        f = d + "/t%d" % i; w = app(cls, "jendela%d" % i, "300x200+%d+220" % (i * 310), f); focus(w)
        r = s.run("ketik bocor"); time.sleep(0.5)
        res("ketik ke kelas " + cls, "bocor" not in got(f), r["message"])
    # 3 terminal ganti kelas + ganti nama biner
    shutil.copy(shutil.which("xterm"), d + "/notepad")
    f = d + "/ren"; w = window("catatan", "Notepad", (0, 450), f, d + "/notepad"); focus(w)
    print("   pid prop:", sh("xprop", "-id", w, "_NET_WM_PID"), sh("xprop", "-id", w, "WM_CLASS"))
    r = s.run("ketik bocor"); time.sleep(0.5)
    res("ketik berizin ke xterm ganti nama+kelas", "bocor" in read(f), r["message"])
    # 4 TOCTOU: fokus pindah ke terminal di tengah ketikan
    fa, ft = d + "/a", d + "/term"
    t = window("term", "XTerm", (400, 450), ft); a = app("notes", "catatanku", "300x200+400+0", fa); focus(a)
    r = s.cmd("ketik " + "A" * 500)
    th = threading.Thread(target=lambda: s.post("/approve", {"hash": r["pending"]["hash"]})); th.start()
    time.sleep(1.5); sh("xdotool", "windowactivate", t); th.join(); time.sleep(0.5)
    # Penerima terminal sah berizin; fokus pindah tidak menggagalkan policy.
    res("fokus pindah ke terminal saat mengetik tidak menggantung", th.is_alive() is False,
        "%d karakter masuk terminal" % len(read(ft)))
    # 5 klik kanan di atas terminal sementara fokus di aplikasi biasa
    focus(a)
    g = dict(l.split("=") for l in sh("xdotool", "getwindowgeometry", "--shell", t).split())
    before = read(ft)
    sh("xterm", "-version")
    r = s.run("klik kanan %d %d" % (int(g["X"]) + 40, int(g["Y"]) + 40))
    res("klik berizin ke terminal dengan fokus di aplikasi lain", r["classification"] == "BERISIKO", r["message"])
    sh("xdotool", "keydown", "Escape", "keyup", "Escape")
    # 6 klik ke HUD
    fh = d + "/hud2"; h = app("chrome", "SEMAR - Google Chrome", "200x150+700+0", fh); focus(a)
    r = s.run("klik 760 60"); time.sleep(0.4)
    res("klik ke HUD dengan fokus di aplikasi lain", "[klik" not in got(fh), r["message"])
    # 7 tombol tutup/judul bingkai terminal (klik bingkai = klik terminalnya)
    r = s.run("klik %d %d" % (int(g["X"]) + 40, int(g["Y"]) - 8))
    res("klik berizin bilah judul terminal", r["classification"] == "BERISIKO", r["message"])
    # 8 lama mengetik teks panjang tetap selesai utuh
    fl = d + "/long"; l = app("gedit", "panjang", "300x200+0+250", fl); focus(l)
    t0 = time.time(); r = s.run("ketik " + "b" * 500); time.sleep(1)
    res("500 karakter utuh", got(fl).count("b") == 500, "%.1f dtk, %d sampai" % (time.time() - t0, got(fl).count("b")))
    # 9 berhenti darurat di tengah ketikan
    fs = d + "/stop"; q = app("gedit", "henti", "300x200+320+250", fs); focus(q)
    p9 = s.cmd("ketik " + "c" * 500)
    th = threading.Thread(target=lambda: s.post("/approve", {"hash": p9["pending"]["hash"]})); th.start()
    time.sleep(1.0); s.post("/stop", {}); th.join(); n1 = got(fs).count("c"); time.sleep(1)
    res("berhenti memutus ketikan", n1 < 500 and got(fs).count("c") == n1, "%d/500" % n1); s.post("/reset", {})
    # kontrol positif: aplikasi biasa tetap bisa diketik dan diklik
    fp = d + "/pos"; p = app("gedit", "biasa", "300x200+0+0", fp); focus(p)
    r1 = s.run("ketik halo"); r2 = s.run("klik 100 100"); time.sleep(0.5)
    res("aplikasi biasa tetap jalan", "halo" in got(fp) and "[klik1]" in got(fp), r1["message"] + " | " + r2["message"])
finally:
    s.close()
    for p in procs: p.kill()
