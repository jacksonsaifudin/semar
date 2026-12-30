#!/usr/bin/env python3
"""Regresi audit keamanan untuk bridge: format kunci kedua prefiks
wajib 64 hex, dan URL API ternormalisasi konsisten dengan doc.

Jalankan dari akar repo: python3 tests/bridge_key_checks.py
"""

import importlib.util
import os
import sys

# Env sintetis sebelum modul dimuat; tidak ada kunci sungguhan.
os.environ.setdefault("MUSE_API_KEY", "uji")
os.environ.setdefault("MUSE_MODEL", "uji")

spec = importlib.util.spec_from_file_location(
    "mandor_bridge", "examples/mandor-bridge.py"
)
bridge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bridge)

failures = 0


def check(name, condition):
    global failures
    print(("AMAN  " if condition else "RENTAN"), name)
    if not condition:
        failures += 1


def key_ok(key):
    try:
        bridge.validate_bridge_key(key)
        return True
    except ValueError as exc:
        # Pesan galat tidak boleh membocorkan nilai kunci.
        # Awalan format boleh disebut; badan kunci tidak boleh.
        body = key.split("_", 2)[-1] if key.startswith("semar_") else key
        assert not body or body not in str(exc), (
            "pesan galat membocorkan kunci"
        )
        return False


hex64 = "10ed42b70e1e66fc47afd12d924b992be2c29ef79b010df7d40a87f1ad967135"
# Tepat 64 hex sah di kedua prefiks (huruf besar/kecil).
check("semar_bridge_ + 64 hex sah", key_ok("semar_bridge_" + hex64))
check("semar_muse_ + 64 hex sah (awalan lama)", key_ok("semar_muse_" + hex64))
check("semar_mandor_ + 64 hex sah", key_ok("semar_mandor_" + hex64))
check("semar_muse_ + 64 HEX besar sah", key_ok("semar_muse_" + hex64.upper()))
# Kurang/lebih/non-hex ditolak di KEDUA prefiks (temuan inti).
for prefix in ("semar_bridge_", "semar_muse_", "semar_mandor_"):
    check(f"{prefix} pendek ditolak", not key_ok(prefix + "abc123"))
    check(f"{prefix} 63 hex ditolak", not key_ok(prefix + hex64[:63]))
    check(f"{prefix} 65 hex ditolak", not key_ok(prefix + hex64 + "a"))
    check(
        f"{prefix} 64 non-hex ditolak",
        not key_ok(prefix + "g" * 32 + "h" * 32),
    )
    check(f"{prefix} kosong ditolak", not key_ok(prefix))
    check(
        f"{prefix} whitespace di dalam ditolak",
        not key_ok(prefix + hex64[:32] + " " + hex64[32:]),
    )
    check(
        f"{prefix} NUL ditolak",
        not key_ok(prefix + hex64[:63] + "\x00"),
    )
    check(
        f"{prefix} homoglyph ditolak",
        not key_ok(prefix + hex64[:63] + "а"),  # a Kiril
    )
    check(
        f"{prefix} newline akhir ditolak",
        not key_ok(prefix + hex64 + "\n"),
    )
check("varian kapital prefiks ditolak",
      not key_ok("SEMAR_MUSE_" + hex64))
check("varian kapital campuran ditolak",
      not key_ok("Semar_Muse_" + "Zx9!mQ2#vL8$pR4&nT7*wZ3@yH6%jF1s"))
check("garis bawah di badan ditolak",
      not key_ok("semar_muse_" + hex64[:63] + "_"))
# Token lama acak kuat tetap sah; yang lemah tetap ditolak.
check("token lama kuat tetap sah", key_ok("Xk9!mQ2#vL8$pR4&nT7*wZ3@yH6%jF1s"))
check("token lama pendek ditolak", not key_ok("pendek123"))

# --- Temuan 6: normalisasi URL API satu sumber dengan doc ---
normalize = getattr(bridge, "normalize_api_url", None)
check("normalize_api_url ada", normalize is not None)
if normalize is not None:
    check(
        "root /v1 dinormalisasi ke chat/completions",
        normalize("https://api.rewind.ai/v1")
        == "https://api.rewind.ai/v1/chat/completions",
    )
    check(
        "root /v1/ trailing slash sama",
        normalize("https://api.rewind.ai/v1/")
        == "https://api.rewind.ai/v1/chat/completions",
    )
    check(
        "URL lengkap tidak diubah",
        normalize("https://api.openai.com/v1/chat/completions")
        == "https://api.openai.com/v1/chat/completions",
    )
    check(
        "trailing slash URL lengkap dibuang",
        normalize("https://api.openai.com/v1/chat/completions/")
        == "https://api.openai.com/v1/chat/completions",
    )
    check(
        "path kustom lain tidak diubah",
        normalize("http://127.0.0.1:11434/v1/chat/completions")
        == "http://127.0.0.1:11434/v1/chat/completions",
    )
    check("query dipertahankan saat normalisasi",
          normalize("https://api.rewind.ai/v1?x=1")
          == "https://api.rewind.ai/v1/chat/completions?x=1")
    check("/v10 bukan root /v1",
          normalize("https://api.rewind.ai/v10")
          == "https://api.rewind.ai/v10")
    # Docstring dan default aktual menyebut endpoint yang sama.
    doc = bridge.__doc__ or ""
    check(
        "docstring menyebut endpoint Rewind lengkap",
        "https://api.rewind.ai/v1/chat/completions" in doc,
    )
    check(
        "docstring menjelaskan normalisasi root /v1",
        "dinormalisasi" in doc,
    )

print("RENTAN: ada" if failures else "RENTAN: 0")
sys.exit(1 if failures else 0)
