#!/usr/bin/env python3
"""Bridge Mandor untuk SEMAR.

SEMAR bicara ke bridge ini di loopback; bridge yang memegang API key
AI dan memanggil penyedia AI yang kompatibel OpenAI. SEMAR sendiri
tidak pernah memegang key dan tidak bicara ke internet.

Jalankan (key hanya lewat environment, tidak pernah ditulis ke berkas
atau dicetak):

    MANDOR_API_KEY=... MANDOR_MODEL=... python3 examples/mandor-bridge.py

Opsional:
    MANDOR_API_URL   bawaan https://api.openai.com/v1/chat/completions
                     (wajib https, kecuali loopback untuk model lokal)
    MANDOR_PORT      bawaan 8791
    MANDOR_TOKEN     WAJIB: token bersama SEMAR<->bridge (samakan
                     dengan --mandor-token-file / SEMAR_MANDOR_TOKEN)

Lalu pasang di SEMAR:

    semar serve --sandbox ~/semar-sandbox \
        --mandor-url http://127.0.0.1:8791/plan

Bridge hanya mendengar 127.0.0.1. Tujuan Bos dikirim ke penyedia AI;
jangan tulis kata sandi/rahasia sebagai tujuan. Token bersama tidak
pernah dikirim mentah: kedua arah membuktikan HMAC atas nonce kedua
pihak dan hash badan persisnya, dalam satu koneksi yang sama.
"""

import hashlib
import hmac
import json
import os
import re
import secrets
import socket
import sys
import threading
import urllib.error
import urllib.request
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

API_KEY = os.environ.get("MANDOR_API_KEY", "")
MODEL = os.environ.get("MANDOR_MODEL", "")
API_URL = os.environ.get(
    "MANDOR_API_URL", "https://api.openai.com/v1/chat/completions"
)
try:
    PORT = int(os.environ.get("MANDOR_PORT", "8791"))
except ValueError:
    PORT = 0
TOKEN = os.environ.get("MANDOR_TOKEN", "")
MAX_BODY = 32 * 1024
MAX_RESPONSE = 256 * 1024
NONCE_RE = re.compile(r"^[0-9a-f]{32,64}$")
MAX_SEEN_NONCES = 1024

_seen_lock = threading.Lock()
_seen_nonces = set()
_seen_order = deque()
_conn_sem = threading.BoundedSemaphore(16)


class NoRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Redirect ditolak: header Authorization tidak boleh diteruskan
    ke host lain atau turun https ke http."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise urllib.error.URLError("redirect dari penyedia AI ditolak")


_OPENER = urllib.request.build_opener(NoRedirectHandler())

SYSTEM_PROMPT = """Kamu Mandor, perencana untuk SEMAR, asisten kontrol komputer Bos.
Tugasmu hanya menyusun rencana langkah perintah SEMAR dari daftar commands
yang diberikan. Balas HANYA JSON valid berbentuk:
{"summary": "satu kalimat Bahasa Indonesia", "steps": ["perintah", ...]}
Aturan keras:
- Maksimal max_steps langkah, urut, tiap langkah persis satu bentuk commands.
- Aplikasi hanya dari daftar apps. Path berkas hanya relatif di sandbox.
- Jangan shell, hapus, kata sandi, uang, URL lokal/privat, berhenti, reset,
  klik koordinat, atau tangkap layar — SEMAR menolak seluruh rencana bila ada.
- Hasil langkah baca/daftar tidak dikembalikan kepadamu; jangan buat rencana
  yang bergantung pada isi yang belum diketahui.
- Langkah berisiko akan berhenti menunggu persetujuan Bos; itu wajar.
- Bila tujuan tidak bisa dikerjakan dengan commands yang ada, balas steps
  berisi [] dan jelaskan keterbatasannya di summary."""


def _truncate_utf8(text, max_bytes):
    encoded = text.encode("utf-8")
    if len(encoded) <= max_bytes:
        return text
    return encoded[:max_bytes].decode("utf-8", errors="ignore")


def _remember_nonce(pair):
    with _seen_lock:
        if pair in _seen_nonces:
            return False
        if len(_seen_order) >= MAX_SEEN_NONCES:
            _seen_nonces.discard(_seen_order.popleft())
        _seen_order.append(pair)
        _seen_nonces.add(pair)
        return True


def _validate_api_url(url):
    parsed = urlsplit(url)
    if parsed.scheme == "https" and parsed.netloc:
        return
    if parsed.scheme == "http" and parsed.hostname in ("127.0.0.1", "::1"):
        return
    raise ValueError("MANDOR_API_URL wajib https (http hanya loopback)")


def ask_ai(payload):
    """Minta rencana ke penyedia AI; kembalikan dict summary/steps."""
    max_steps = payload.get("max_steps", 8)
    if not isinstance(max_steps, int) or isinstance(max_steps, bool):
        raise ValueError("max_steps tidak valid")
    max_steps = max(1, min(8, max_steps))
    apps = payload.get("apps", [])
    commands = payload.get("commands", [])
    if not isinstance(apps, list) or not all(isinstance(a, str) for a in apps):
        raise ValueError("apps tidak valid")
    if not isinstance(commands, list) or not all(
        isinstance(c, str) for c in commands
    ):
        raise ValueError("commands tidak valid")
    user = json.dumps(
        {
            "goal": payload["goal"],
            "apps": apps,
            "commands": commands,
            "max_steps": max_steps,
        },
        ensure_ascii=False,
    )
    body = json.dumps(
        {
            "model": MODEL,
            "messages": [
                {"role": "system", "content": SYSTEM_PROMPT},
                {"role": "user", "content": user},
            ],
            "temperature": 0.2,
        }
    ).encode("utf-8")
    request = urllib.request.Request(
        API_URL,
        data=body,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {API_KEY}",
        },
        method="POST",
    )
    with _OPENER.open(request, timeout=55) as response:
        raw = response.read(MAX_RESPONSE + 1)
    if len(raw) > MAX_RESPONSE:
        raise ValueError("respons AI terlalu besar")
    data = json.loads(raw.decode("utf-8"))
    content = data["choices"][0]["message"]["content"].strip()
    # Model kadang membungkus JSON dengan pagar kode; kupas seperlunya.
    if content.startswith("```"):
        content = content.strip("`")
        if content.lower().startswith("json"):
            content = content[4:]
        content = content.strip()
    plan = json.loads(content)
    if not isinstance(plan, dict):
        raise ValueError("bentuk rencana AI tidak valid")
    summary = plan.get("summary", "")
    steps = plan.get("steps", [])
    if not isinstance(summary, str) or not isinstance(steps, list):
        raise ValueError("bentuk rencana AI tidak valid")
    if not all(isinstance(step, str) for step in steps) or len(steps) > max_steps:
        raise ValueError("steps AI mengandung non-string atau melebihi batas")
    return {"summary": _truncate_utf8(summary, 500), "steps": steps}


class ExclusiveThreadingHTTPServer(ThreadingHTTPServer):
    # Di Windows SO_REUSEADDR memungkinkan proses lokal lain membajak
    # port yang sedang aktif; pakai eksklusif bila tersedia.
    allow_reuse_address = False
    daemon_threads = True

    def server_bind(self):
        if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):
            self.socket.setsockopt(
                socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1
            )
        super().server_bind()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    timeout = 10
    _pending_bridge_nonces = {}
    _bn_lock = threading.Lock()

    def log_message(self, *_args):
        pass  # Tujuan Bos tidak dicatat ke log.

    def _single_header(self, name):
        vals = self.headers.get_all(name)
        if not vals:
            return None, True
        if len(vals) > 1:
            return None, False
        return vals[0], True

    def _send(self, status, payload, proof_for=None, close=True):
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        if close:
            self.send_header("Connection", "close")
            self.close_connection = True
        if proof_for is not None:
            proof = hmac.new(
                TOKEN.encode("utf-8"), proof_for(body), hashlib.sha256
            ).hexdigest()
            self.send_header("X-Mandor-Proof", proof)
        self.end_headers()
        self.wfile.write(body)

    def _read_bounded_body(self):
        if self.headers.get("Transfer-Encoding") is not None:
            return None, 400
        cl_raw, ok = self._single_header("Content-Length")
        if not ok or cl_raw is None or not cl_raw.isdigit():
            return None, 400
        length = int(cl_raw)
        if length <= 0 or length > MAX_BODY:
            return None, 413
        raw = self.rfile.read(length)
        if len(raw) != length:
            return None, 400
        return raw, None

    def do_POST(self):
        if not _conn_sem.acquire(blocking=False):
            return self._send(503, {"error": "bridge sibuk"})
        try:
            # Hanya SEMAR lokal: Host persis, tanpa Origin browser
            # (termasuk Origin kosong).
            host, ok_host = self._single_header("Host")
            if (
                not ok_host
                or host != f"127.0.0.1:{PORT}"
                or self.headers.get("Origin") is not None
            ):
                return self._send(403, {"error": "asal tidak diterima"})
            ct, ok_ct = self._single_header("Content-Type")
            if not ok_ct or ct is None or not (
                ct == "application/json" or ct.startswith("application/json;")
            ):
                return self._send(400, {"error": "content-type harus application/json"})
            raw, err_code = self._read_bounded_body()
            if err_code is not None:
                return self._send(err_code, {"error": "body tidak valid/terlalu besar"})

            if self.path == "/plan/hello":
                # Buktikan memegang token bersama sebelum SEMAR
                # mengirim tujuan apa pun. Nonce bridge diikat ke
                # koneksi ini; langkah rencana wajib koneksi sama.
                try:
                    nonce = json.loads(raw.decode("utf-8"))["nonce"]
                except Exception:
                    return self._send(400, {"error": "nonce tidak valid"})
                if not isinstance(nonce, str) or not NONCE_RE.fullmatch(nonce):
                    return self._send(400, {"error": "nonce tidak valid"})
                b_nonce = secrets.token_hex(16)
                with self._bn_lock:
                    if len(self._pending_bridge_nonces) > 64:
                        self._pending_bridge_nonces.clear()
                    self._pending_bridge_nonces[id(self.connection)] = (
                        nonce,
                        b_nonce,
                    )
                return self._send(
                    200,
                    {"ok": True, "bridge_nonce": b_nonce},
                    proof_for=lambda _b: f"hello:{nonce}:{b_nonce}".encode("utf-8"),
                    close=False,
                )

            if self.path != "/plan":
                return self._send(404, {"error": "tidak ditemukan"})
            c_nonce, ok1 = self._single_header("X-Mandor-Nonce")
            b_nonce, ok2 = self._single_header("X-Mandor-Bridge-Nonce")
            given_sig, ok3 = self._single_header("X-Mandor-Auth")
            if not (ok1 and ok2 and ok3) or not c_nonce or not b_nonce or not given_sig:
                return self._send(400, {"error": "header autentikasi tidak lengkap"})
            if not (NONCE_RE.fullmatch(c_nonce) and NONCE_RE.fullmatch(b_nonce)):
                return self._send(400, {"error": "nonce tidak valid"})
            with self._bn_lock:
                bound = self._pending_bridge_nonces.pop(id(self.connection), None)
            if bound != (c_nonce, b_nonce) or not _remember_nonce((c_nonce, b_nonce)):
                return self._send(
                    401, {"error": "nonce tidak terikat ke handshake atau replay"}
                )
            req_hash = hashlib.sha256(raw).hexdigest()
            expected_sig = hmac.new(
                TOKEN.encode("utf-8"),
                f"req:{c_nonce}:{b_nonce}:{req_hash}".encode("utf-8"),
                hashlib.sha256,
            ).hexdigest()
            # Bandingkan bytes: header non-ASCII tidak boleh crash.
            if not hmac.compare_digest(
                given_sig.encode("utf-8", "ignore"), expected_sig.encode("utf-8")
            ):
                return self._send(401, {"error": "tanda tangan permintaan salah"})
            try:
                payload = json.loads(raw.decode("utf-8"))
                if not isinstance(payload, dict) or not isinstance(
                    payload.get("goal"), str
                ):
                    raise ValueError("goal wajib string")
                plan = ask_ai(payload)
            except (ValueError, KeyError, IndexError, json.JSONDecodeError):
                return self._send(502, {"error": "rencana AI tidak valid"})
            except urllib.error.URLError:
                return self._send(502, {"error": "penyedia AI tidak terjangkau"})
            return self._send(
                200,
                plan,
                proof_for=lambda body: (
                    f"resp:{c_nonce}:{b_nonce}:{req_hash}:"
                    f"{hashlib.sha256(body).hexdigest()}"
                ).encode("utf-8"),
                close=True,
            )
        finally:
            _conn_sem.release()


def main():
    if (
        not API_KEY
        or not MODEL
        or not (16 <= len(TOKEN) <= 256)
        or not all(33 <= ord(c) <= 126 for c in TOKEN)
        or not (1 <= PORT <= 65535)
    ):
        print(
            "Wajib MANDOR_API_KEY, MANDOR_MODEL, MANDOR_TOKEN "
            "(16-256 karakter grafis ASCII), dan MANDOR_PORT sah.",
            file=sys.stderr,
        )
        return 1
    try:
        _validate_api_url(API_URL)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    server = ExclusiveThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    print(f"Bridge Mandor mendengar http://127.0.0.1:{PORT}/plan")
    print("Pasang di SEMAR: --mandor-url http://127.0.0.1:%d/plan" % PORT)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
