#!/bin/sh
# tools/layout-probe/run.sh <C++ casparcg-client binary> [home]
# Builds the probe, starts the C++ client under a fresh Xvfb with it
# preloaded and prints the PROBE lines: the panel heights and size hints
# that crates/caspar-ui/src/dock.rs (qt_hints, CPP_RIGHT_COLUMN) copies.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
client=$1
home=${2:-$(mktemp -d)}
out=$(mktemp -d)
g++ -shared -fPIC -O1 -o "$out/libprobe.so" "$here/probe.cpp" $(pkg-config --cflags --libs Qt6Widgets)
display=:97
Xvfb $display -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
sleep 1
DISPLAY=$display openbox >/dev/null 2>&1 &
wm=$!
sleep 1
mkdir -p "$home"
# A first run creates the database; What's New would cover the window.
if [ ! -f "$home/.CasparCG/Client/Database.s3db" ]; then
    DISPLAY=$display HOME=$home XDG_CONFIG_HOME=$home/.config timeout 10 "$client" >/dev/null 2>&1 || true
    sqlite3 "$home/.CasparCG/Client/Database.s3db" \
        "INSERT OR REPLACE INTO Configuration (Name, Value) VALUES ('HideWhatsNew', 'true');"
fi
DISPLAY=$display HOME=$home XDG_CONFIG_HOME=$home/.config PROBE_MS=8000 \
    LD_PRELOAD="$out/libprobe.so" timeout 14 "$client" 2>&1 | grep PROBE || true
kill $wm $xvfb 2>/dev/null || true
