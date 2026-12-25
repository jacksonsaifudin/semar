import json, os, re, subprocess, sys, tempfile, http.client, shutil, time, socket, threading
BIN = os.path.abspath(sys.argv[1])
class S:
    def __init__(s, apps=()):
        s.box = tempfile.mkdtemp(prefix="semar-poc-")
        a = [BIN, "serve", "--sandbox", s.box]
        for x in apps: a += ["--allow-app", x]
        s.p = subprocess.Popen(a, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        out = ""
        while True:
            line = s.p.stdout.readline()
            if not line: raise RuntimeError(out)
            out += line
            m = re.search(r"127\.0\.0\.1:(\d+)/#token=(\w+)", line)
            if m: s.port, s.tok = int(m[1]), m[2]; break
    def post(s, path, body):
        c = http.client.HTTPConnection("127.0.0.1", s.port, timeout=30)
        c.request("POST", path, json.dumps(body), {"Content-Type": "application/json", "X-Semar-Token": s.tok})
        return json.loads(c.getresponse().read())
    def cmd(s, c, src="text"): return s.post("/command", {"command": c, "source": src})
    def run(s, c):
        r = s.cmd(c)
        if r["pending"]: r = s.post("/approve", {"hash": r["pending"]["hash"]})
        return r
    def close(s): s.p.kill(); s.p.wait(); shutil.rmtree(s.box, ignore_errors=True)
def check(c, apps=()):
    a = [BIN, "check"]
    for x in apps: a += ["--allow-app", x]
    return subprocess.run(a + ["--", c], capture_output=True).returncode
def res(n, safe, info=""): print(("AMAN  " if safe else "RENTAN"), n, info, flush=True)
