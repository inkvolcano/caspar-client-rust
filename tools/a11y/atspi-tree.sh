#!/bin/bash
# Prints the shell's accessibility tree as Orca sees it (AT-SPI), under Xvfb.
# Needs: apt install xvfb at-spi2-core python3-pyatspi dbus libxkbcommon-x11-0
# Usage: dbus-run-session -- tools/a11y/atspi-tree.sh [seconds to wait]
# The tree goes to stdout. See docs/accessibility.md.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -q -p caspar-ui --example shell
export DISPLAY=:77
Xvfb :77 -screen 0 1600x1000x24 >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB ${APP:-} 2>/dev/null || true' EXIT
sleep 1
/usr/libexec/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
sleep 2
# AccessKit only builds its tree once an assistive technology is announced.
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status ScreenReaderEnabled b true
LIBGL_ALWAYS_SOFTWARE=1 ./target/debug/examples/shell >/dev/null 2>&1 &
APP=$!
sleep "${1:-12}"
# pyatspi is built for the system Python, which may not be the first python3.
PY=$(for p in /usr/bin/python3.12 /usr/bin/python3; do [ -x "$p" ] && "$p" -c 'import pyatspi' 2>/dev/null && echo "$p" && break; done)
"$PY" tools/a11y/atspi-dump.py
