#!/usr/bin/env bash
# What Orca reads out in the Rust client and, when given, the C++ one (work
# item 357): the window, the menus, the rundown rows, the Inspector fields,
# the Settings dialog and the status bar. Writes a side-by-side table.
#
#   tools/a11y/orca/run.sh [path/to/C++/Shell/casparcg-client] [out-dir]
#
# out-dir defaults to target/orca; report.md is the table, <kind>.json the
# scenes, <kind>-orca.debug Orca's whole debug log. RUST_BIN overrides the
# Rust binary (default target/debug/caspar-client, built if missing).
#
# Needs (Ubuntu 24.04): xvfb openbox xdotool dbus at-spi2-core
# python3-pyatspi orca speech-dispatcher espeak-ng. No sound card: speech
# goes to an ALSA null device (Orca stalls if speech-dispatcher cannot
# play). Takes about 3 minutes per client.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
CPP="${1:-}"
OUT="${2:-$ROOT/target/orca}"
RUST_BIN="${RUST_BIN:-$ROOT/target/debug/caspar-client}"
[[ -x "$RUST_BIN" ]] || (cd "$ROOT" && cargo build -q -p caspar-client)
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

if [[ -z "${INSIDE_SESSION:-}" ]]; then
    export XDG_RUNTIME_DIR="$(mktemp -d)"
    chmod 700 "$XDG_RUNTIME_DIR"
    export ORCA_HOME="$XDG_RUNTIME_DIR/orca-home"
    mkdir -p "$ORCA_HOME/prefs" "$ORCA_HOME/.config/speech-dispatcher"
    printf 'pcm.!default { type null }\n' > "$ORCA_HOME/.asoundrc"
    cat > "$ORCA_HOME/.config/speech-dispatcher/speechd.conf" <<'EOF'
AudioOutputMethod "alsa"
DefaultModule espeak-ng
AddModule "espeak-ng" "sd_espeak-ng" "espeak-ng.conf"
EOF
    # -displayfd: parallel runs never fight over a display number.
    exec 3< <(Xvfb -displayfd 1 -screen 0 1600x1300x24 2>/dev/null)
    XVFB=$!
    read -r NUMBER <&3
    export DISPLAY=":$NUMBER"
    trap 'kill $XVFB 2>/dev/null || true; rm -rf "$XDG_RUNTIME_DIR"' EXIT
    INSIDE_SESSION=1 RUST_BIN="$RUST_BIN" exec dbus-run-session -- "$0" "$CPP" "$OUT"
fi

/usr/libexec/at-spi-bus-launcher --launch-immediately > /dev/null 2>&1 &
sleep 2
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status ScreenReaderEnabled b true
openbox > /dev/null 2>&1 &
sleep 1

PY=$(for p in /usr/bin/python3.12 /usr/bin/python3; do [ -x "$p" ] && "$p" -c 'import pyatspi' 2>/dev/null && echo "$p" && break; done)
"$PY" "$ROOT/tools/a11y/orca/read_out.py" rust "$RUST_BIN" "$OUT"
if [[ -n "$CPP" ]]; then
    "$PY" "$ROOT/tools/a11y/orca/read_out.py" cpp "$CPP" "$OUT" || true
fi
# speech-dispatcher outlives Orca; it is ours alone (this session's socket).
pkill -f "speech-dispatcher.*$XDG_RUNTIME_DIR" 2>/dev/null || true
"$PY" "$ROOT/tools/a11y/orca/report.py" "$OUT" > "$OUT/report.md"
cat "$OUT/report.md"
"$PY" "$ROOT/tools/a11y/orca/report.py" "$OUT" --check
