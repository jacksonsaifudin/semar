#!/usr/bin/env python3
"""Cek defensif bridge Mandor: jalankan bridge dengan env uji dulu.

    MANDOR_API_KEY=uji MANDOR_MODEL=uji MANDOR_TOKEN=token-uji-1234567890123456789012 \
    MANDOR_PORT=18791 python3 examples/mandor-bridge.py &
    python3 tests/bridge_checks.py 18791

Skenario kunci/rotasi/protokol di bawah menyalakan bridge uji
sendiri di port bebas dengan kunci sintetis; laporan kegagalan
dipakai sebagai jalur terautentikasi yang tidak memanggil AI.
"""

import hashlib
import os
import hmac
import json
import socket
import subprocess
import tempfile
import time
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8791
TOKEN = "token-uji-1234567890123456789012"


def raw(request: bytes) -> bytes:
    with socket.create_connection(("127.0.0.1", PORT), timeout=3) as sock:
        sock.sendall(request)
        return sock.recv(4096)


def check(name, condition):
    print(("AMAN  " if condition else "RENTAN"), name)
    return condition


ok = True
# Hello dengan Content-Length raksasa ditolak, bukan OOM/hang.
resp = raw(
    f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
    "Content-Type: application/json\r\nContent-Length: 99999999\r\n\r\n".encode()
)
ok &= check("hello body raksasa 413", b"413" in resp.splitlines()[0])

# Origin kosong ditolak.
body = b'{"nonce":"' + b"a" * 32 + b'"}'
resp = raw(
    f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nOrigin: \r\n"
    f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n".encode()
    + body
)
ok &= check("origin kosong 403", b"403" in resp.splitlines()[0])

# Handshake + rencana tanpa tanda tangan sah ditolak 401, tidak crash.
with socket.create_connection(("127.0.0.1", PORT), timeout=3) as sock:
    nonce = "b" * 32
    hello = json.dumps({"nonce": nonce}).encode()
    sock.sendall(
        f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
        f"Content-Type: application/json\r\nContent-Length: {len(hello)}\r\n\r\n".encode()
        + hello
    )
    data = b""
    while b"\r\n\r\n" not in data:
        data += sock.recv(4096)
    head, rest = data.split(b"\r\n\r\n", 1)
    length = int(
        [l for l in head.split(b"\r\n") if l.lower().startswith(b"content-length")][0]
        .split(b":")[1]
    )
    while len(rest) < length:
        rest += sock.recv(4096)
    bridge_nonce = json.loads(rest[:length])["bridge_nonce"]
    proof = [
        l for l in head.split(b"\r\n") if l.lower().startswith(b"x-mandor-proof")
    ][0].split(b":", 1)[1].strip().decode()
    expected = hmac.new(
        TOKEN.encode(),
        f"hello:127.0.0.1:{PORT}/plan:{nonce}:{bridge_nonce}".encode(),
        hashlib.sha256,
    ).hexdigest()
    ok &= check("proof hello sah", hmac.compare_digest(proof, expected))
    payload = json.dumps({"goal": "status"}).encode()
    sock.sendall(
        f"POST /plan HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
        "Content-Type: application/json\r\n"
        f"X-Mandor-Nonce: {nonce}\r\nX-Mandor-Bridge-Nonce: {bridge_nonce}\r\n"
        "X-Mandor-Auth: salah\r\n"
        f"Content-Length: {len(payload)}\r\n\r\n".encode()
        + payload
    )
    resp = sock.recv(4096)
    ok &= check("tanda tangan salah 401", b"401" in resp.splitlines()[0])

# 100 hello lalu putus tidak mengunci bridge (state per koneksi).
for i in range(100):
    body = json.dumps({"nonce": f"{i:032x}"}).encode()
    raw(
        f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
        f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n".encode()
        + body
    )
body = json.dumps({"nonce": "c" * 32}).encode()
resp = raw(
    f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
    f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n".encode()
    + body
)
ok &= check("hello sesudah 100 putus tetap 200", b"200" in resp.splitlines()[0])

# Content-Length digit Unicode ditolak 400, bukan crash.
resp = raw(
    f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
    "Content-Type: application/json\r\nContent-Length: \u00b2\r\n\r\n".encode("utf-8")
)
ok &= check("content-length unicode 400", b"400" in resp.splitlines()[0])

# Kunci JSON dobel di hello ditolak.
body = b'{"nonce":"' + b"d" * 32 + b'","nonce":"' + b"e" * 32 + b'"}'
resp = raw(
    f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
    f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n".encode()
    + body
)
ok &= check("kunci dobel hello 400", b"400" in resp.splitlines()[0])

# 16 koneksi drip header menggantung memenuhi semua slot; hello sah
# tetap dilayani karena koneksi belum-autentikasi tertua dikorbankan.
drips = []
try:
    for _ in range(16):
        sock = socket.create_connection(("127.0.0.1", PORT), timeout=3)
        sock.sendall(
            f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n".encode()
        )
        drips.append(sock)
    body = json.dumps({"nonce": "f" * 32}).encode()
    resp = raw(
        f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n"
        f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n".encode()
        + body
    )
    ok &= check(
        "hello sah tetap 200 saat 16 drip menggantung",
        bool(resp) and b"200" in resp.splitlines()[0],
    )
finally:
    for sock in drips:
        sock.close()


# --- Kunci, rotasi, pencabutan, protokol (bridge uji sendiri) ---
KUNCI_BARU = (
    "semar_mandor_9f2c41a8b7d305e6f1a94c2d8b6703e5a1f4c9d2b806735e9a3f5c1d7b20486a"
)
KUNCI_LAMA_UJI = "token-uji-1234567890123456789012"
BRIDGE_PY = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "examples", "mandor-bridge.py"
)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def start_bridge(env_extra, args=()):
    port = free_port()
    env = dict(os.environ)
    for name in (
        "MANDOR_TOKEN",
        "MANDOR_TOKEN_NEXT",
        "MANDOR_TOKEN_FILE",
        "MANDOR_TOKEN_NEXT_FILE",
    ):
        env.pop(name, None)
    env.update(
        {
            "MANDOR_API_KEY": "uji",
            "MANDOR_MODEL": "uji",
            "MANDOR_PORT": str(port),
        }
    )
    env.update(env_extra)
    proc = subprocess.Popen(
        [sys.executable, BRIDGE_PY, *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    deadline = time.time() + 5
    while time.time() < deadline:
        if proc.poll() is not None:
            break
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.3):
                return proc, port
        except OSError:
            time.sleep(0.05)
    return proc, port


def stop_bridge(proc):
    proc.terminate()
    try:
        out, err = proc.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        out, err = proc.communicate(timeout=5)
    return out + err


def exchange(port, key, payload, sign=True):
    """Hello + permintaan bertanda tangan; kembalikan (status, body, head)."""
    nonce = "a1" * 16
    hello = json.dumps({"nonce": nonce}).encode()
    with socket.create_connection(("127.0.0.1", port), timeout=3) as sock:
        sock.sendall(
            f"POST /plan/hello HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            f"Content-Type: application/json\r\nContent-Length: {len(hello)}\r\n\r\n".encode()
            + hello
        )
        data = b""
        while b"\r\n\r\n" not in data:
            data += sock.recv(4096)
        head, rest = data.split(b"\r\n\r\n", 1)
        length = int(
            [l for l in head.split(b"\r\n") if l.lower().startswith(b"content-length")][0]
            .split(b":")[1]
        )
        while len(rest) < length:
            rest += sock.recv(4096)
        bridge_nonce = json.loads(rest[:length])["bridge_nonce"]
        body = json.dumps(payload).encode()
        auth = ""
        if sign:
            sig = hmac.new(
                key.encode(),
                f"req:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}:"
                f"{hashlib.sha256(body).hexdigest()}".encode(),
                hashlib.sha256,
            ).hexdigest()
            auth = (
                f"X-Mandor-Nonce: {nonce}\r\n"
                f"X-Mandor-Bridge-Nonce: {bridge_nonce}\r\n"
                f"X-Mandor-Auth: {sig}\r\n"
            )
        sock.sendall(
            f"POST /plan HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            f"Content-Type: application/json\r\n{auth}"
            f"Content-Length: {len(body)}\r\n\r\n".encode()
            + body
        )
        resp = b""
        while b"\r\n\r\n" not in resp:
            chunk = sock.recv(4096)
            if not chunk:
                break
            resp += chunk
        rhead, rrest = resp.split(b"\r\n\r\n", 1)
        rlength = int(
            [l for l in rhead.split(b"\r\n") if l.lower().startswith(b"content-length")][0]
            .split(b":")[1]
        )
        while len(rrest) < rlength:
            rrest += sock.recv(4096)
        status = int(rhead.splitlines()[0].split()[1])
        return status, rrest[:rlength], head


LAPORAN = {
    "versi_protokol": 1,
    "jenis": "laporan_kegagalan",
    "id_tugas": "tugas-uji-1",
    "anggaran": {"sisa_langkah": 5, "sisa_berisiko": 1, "sisa_waktu_detik": 30},
    "ringkasan_kegagalan": {
        "sumber": "observasi_tak_tepercaya",
        "untuk": "laporan_kegagalan_bukan_replan",
        "langkah_ke": 2,
        "jenis": "verifikasi_gagal",
        "diff": ["dialog_terbuka"],
    },
}

# Jendela rotasi: current lama + next baru sama-sama diterima,
# laporan dibalas tanda terima tanpa langkah pengganti.
proc, port = start_bridge(
    {"MANDOR_TOKEN": KUNCI_LAMA_UJI, "MANDOR_TOKEN_NEXT": KUNCI_BARU}
)
try:
    status, body, head = exchange(port, KUNCI_LAMA_UJI, LAPORAN)
    ok &= check("rotasi kunci lama diterima", status == 200)
    ok &= check(
        "laporan tanda terima tanpa steps",
        b'"diterima": true' in body and b"steps" not in body,
    )
    ok &= check("proof-next rotasi ada", b"x-mandor-proof-next" in head.lower())
    status, body, _ = exchange(port, KUNCI_BARU, LAPORAN)
    ok &= check("rotasi kunci baru diterima", status == 200)
    status, body, _ = exchange(port, "kunci-salah-12345678901234567890ab", LAPORAN)
    ok &= check(
        "kunci salah 401 auth_ditolak",
        status == 401 and b"auth_ditolak" in body,
    )
    ok &= check("kunci tidak bocor di respons", KUNCI_BARU.encode() not in body)
    status, body, _ = exchange(port, KUNCI_BARU, LAPORAN, sign=False)
    ok &= check(
        "tanpa header kunci 401 auth_ditolak",
        status == 401 and b"auth_ditolak" in body,
    )
    versi = dict(LAPORAN, versi_protokol=99)
    status, body, _ = exchange(port, KUNCI_BARU, versi)
    ok &= check(
        "versi tak dikenal 426 versi_tak_dikenal",
        status == 426 and b"versi_tak_dikenal" in body,
    )
    status, body, _ = exchange(port, "kunci-salah-12345678901234567890ab", versi)
    ok &= check("auth diperiksa sebelum versi/isi", status == 401)
    anggaran = json.loads(json.dumps(LAPORAN))
    anggaran["anggaran"]["sisa_langkah"] = 99
    status, body, _ = exchange(port, KUNCI_BARU, anggaran)
    ok &= check(
        "anggaran melampaui batas 400 isi_ditolak",
        status == 400 and b"isi_ditolak" in body,
    )
    rencana_ringkas = {
        "versi_protokol": 1,
        "id_tugas": "tugas-uji-2",
        "anggaran": {"sisa_langkah": 5, "sisa_berisiko": 1, "sisa_waktu_detik": 30},
        "goal": "cek status",
        "ringkasan_kegagalan": LAPORAN["ringkasan_kegagalan"],
    }
    status, body, _ = exchange(port, KUNCI_BARU, rencana_ringkas)
    ok &= check("ringkasan bukan jalur replan 400", status == 400)
finally:
    keluaran = stop_bridge(proc)
ok &= check(
    "kunci tidak bocor di log bridge",
    KUNCI_BARU.encode() not in keluaran and KUNCI_LAMA_UJI.encode() not in keluaran,
)

# Pencabutan eksplisit sesudah jendela: hanya kunci baru tersisa,
# kunci lama langsung ditolak.
proc, port = start_bridge({"MANDOR_TOKEN": KUNCI_BARU})
try:
    status, _, _ = exchange(port, KUNCI_LAMA_UJI, LAPORAN)
    ok &= check("kunci lama dicabut 401", status == 401)
    status, _, _ = exchange(port, KUNCI_BARU, LAPORAN)
    ok &= check("kunci baru tetap diterima sesudah pencabutan", status == 200)
finally:
    stop_bridge(proc)

# Berkas token menang atas env.
with tempfile.TemporaryDirectory() as tmp:
    token_file = os.path.join(tmp, "kunci.txt")
    with open(token_file, "w", encoding="utf-8") as fh:
        fh.write(KUNCI_BARU + "\n")
    os.chmod(token_file, 0o600)
    proc, port = start_bridge(
        {"MANDOR_TOKEN": KUNCI_LAMA_UJI}, args=("--token-file", token_file)
    )
    try:
        status, _, _ = exchange(port, KUNCI_BARU, LAPORAN)
        ok &= check("berkas token menang atas env (kunci berkas sah)", status == 200)
        status, _, _ = exchange(port, KUNCI_LAMA_UJI, LAPORAN)
        ok &= check("kunci env kalah dari berkas 401", status == 401)
    finally:
        stop_bridge(proc)

# Kunci lemah/contoh: bridge menolak jalan, tanpa mencetak kunci.
for lemah, nama in (
    ("semar_mandor_" + "0" * 64, "kunci contoh nol ditolak saat mulai"),
    ("abababababababababababababababab", "kunci berulang ditolak saat mulai"),
    ("abcdefghijklmnopqrstuvwxyzabcdef", "kunci berurutan ditolak saat mulai"),
):
    proc, _port = start_bridge({"MANDOR_TOKEN": lemah})
    keluaran = stop_bridge(proc)
    ok &= check(nama, proc.returncode not in (0, None) and lemah.encode() not in keluaran)

print("RENTAN: 0" if ok else "RENTAN: ada")
raise SystemExit(0 if ok else 1)
