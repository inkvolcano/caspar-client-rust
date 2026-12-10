#!/usr/bin/env bash
# The client as a native Wayland client (work item 356): starts a headless
# sway with XWayland off, then runs tools/wayland/check.py against the Rust
# client and, when given, the C++ one, and writes a side-by-side table.
#
#   tools/wayland/run.sh [path/to/C++/Shell/casparcg-client] [out-dir]
#
# out-dir defaults to target/wayland and gets report.md, <kind>.json, the
# clients' logs (with WAYLAND_DEBUG wire traces) and screenshots.
# RUST_BIN overrides the Rust binary (default target/debug/caspar-client,
# built here if missing).
#
# Needs (Ubuntu 24.04): sway wtype wl-clipboard grim at-spi2-core
# python3-pyatspi dbus, python3-gi gir1.2-gtk-3.0 (the drag-and-drop check's
# stand-in file manager), and for the input-method check fcitx5 fcitx5-pinyin
# (plus fcitx5-frontend-qt6 for the Qt client with QT_IM_MODULE=fcitx).
# Runs as any user; does not need a GPU (pixman renderer, software GL).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CPP="${1:-}"
OUT="${2:-$ROOT/target/wayland}"
RUST_BIN="${RUST_BIN:-$ROOT/target/debug/caspar-client}"
[[ -x "$RUST_BIN" ]] || (cd "$ROOT" && cargo build -q -p caspar-client)
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
# The app_id is the executable's name, as Qt's (window_chrome::app_id); the
# packages install it as casparcg-client, so run it under that name.
if [[ -z "${INSIDE_SESSION:-}" && "$(basename "$RUST_BIN")" != casparcg-client ]]; then
    ln -f "$RUST_BIN" "$OUT/casparcg-client" 2>/dev/null || cp "$RUST_BIN" "$OUT/casparcg-client"
    RUST_BIN="$OUT/casparcg-client"
fi

if [[ -z "${INSIDE_SESSION:-}" ]]; then
    export XDG_RUNTIME_DIR="$(mktemp -d)"
    chmod 700 "$XDG_RUNTIME_DIR"
    cat > "$XDG_RUNTIME_DIR/sway.conf" <<'EOF'
xwayland disable
output * resolution 1600x1000 scale 1
input type:keyboard repeat_delay 300
input type:keyboard repeat_rate 25
default_border none
EOF
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
        sway -c "$XDG_RUNTIME_DIR/sway.conf" > "$OUT/sway.log" 2>&1 &
    SWAY_PID=$!
    trap 'kill $SWAY_PID 2>/dev/null || true; rm -rf "$XDG_RUNTIME_DIR"' EXIT
    for _ in $(seq 50); do
        ls "$XDG_RUNTIME_DIR"/sway-ipc.* > /dev/null 2>&1 && ls "$XDG_RUNTIME_DIR"/wayland-* > /dev/null 2>&1 && break
        sleep 0.2
    done
    export WAYLAND_DISPLAY="$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-? | head -1)")"
    export SWAYSOCK="$(ls "$XDG_RUNTIME_DIR"/sway-ipc.* | head -1)"
    unset DISPLAY
    # One session bus for the AT-SPI bus, fcitx5 and the clients.
    INSIDE_SESSION=1 RUST_BIN="$RUST_BIN" exec dbus-run-session -- "$0" "$CPP" "$OUT"
fi

/usr/libexec/at-spi-bus-launcher --launch-immediately > /dev/null 2>&1 &
sleep 2
# Both toolkits build their tree only once an assistive technology is announced.
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status ScreenReaderEnabled b true
# One virtual keyboard for the whole run: without a keyboard the seat has no
# keyboard focus, and a client is only told about the clipboard while it has it.
wtype -s 3600000 &
KEEP_KEYBOARD=$!
trap 'kill $KEEP_KEYBOARD 2>/dev/null || true' EXIT
sleep 1

PY=$(for p in /usr/bin/python3.12 /usr/bin/python3; do [ -x "$p" ] && "$p" -c 'import pyatspi' 2>/dev/null && echo "$p" && break; done)
STATUS=0
"$PY" "$ROOT/tools/wayland/check.py" rust "$RUST_BIN" "$OUT" || STATUS=$?
if [[ -n "$CPP" ]]; then
    "$PY" "$ROOT/tools/wayland/check.py" cpp "$CPP" "$OUT" || true
fi
# Drag and drop (item 419): two windows, a virtual mouse and a GTK stand-in
# for a file manager; with the C++ binary also C++ <-> Rust and C++ <-> C++.
"$PY" "$ROOT/tools/wayland/dnd.py" "$RUST_BIN" "$OUT" "$CPP" || STATUS=$?
"$PY" "$ROOT/tools/wayland/report.py" "$OUT" > "$OUT/report.md"
if [[ -f "$OUT/dnd.md" ]]; then
    printf '\n' >> "$OUT/report.md"
    cat "$OUT/dnd.md" >> "$OUT/report.md"
fi
cat "$OUT/report.md"
exit $STATUS
