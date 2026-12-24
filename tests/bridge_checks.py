#!/usr/bin/env python3
"""Cek defensif bridge Mandor: jalankan bridge dengan env uji dulu.

    MANDOR_API_KEY=uji MANDOR_MODEL=uji MANDOR_TOKEN=token-uji-1234567890 \
    MANDOR_PORT=18791 python3 examples/mandor-bridge.py &
    python3 tests/bridge_checks.py 18791
"""

import hashlib
import hmac
import json
import socket
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8791
TOKEN = "token-uji-1234567890"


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
        f"hello:{nonce}:{bridge_nonce}".encode(),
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

print("RENTAN: 0" if ok else "RENTAN: ada")
raise SystemExit(0 if ok else 1)
