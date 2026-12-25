#!/bin/sh
# Pakai: tests/x11_checks/x11.sh /path/absolut/semar
# Butuh: Xvfb openbox xdotool xprop xwininfo xev xterm. Hanya di layar virtual.
export DISPLAY=:${XD:-91}
here=$(cd "$(dirname "$0")" && pwd)
Xvfb "$DISPLAY" -screen 0 1280x800x24 >/dev/null 2>&1 & X=$!
sleep 1; openbox >/dev/null 2>&1 & W=$!; sleep 1
python3 "$here/x11_checks.py" "$1"; kill $W $X
