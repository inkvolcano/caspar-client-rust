#!/usr/bin/env bash
# The Rust Inspector next to the C++ one, for every item of fixture.xml.
#
#   tests/visual/inspector/run.sh [cpp-dir]
#
# Renders the Rust pictures under Xvfb into target/visual/inspector/rust,
# then writes the side-by-side and difference pictures to
# docs/visual/inspector/ and prints the Markdown table for
# docs/visual/inspector.md. cpp-dir defaults to target/visual/inspector/cpp,
# which oracle/visual_inspector/build.sh writes.
#
# Needs: Xvfb, libxkbcommon-x11-0, python3 with Pillow (python3-pil).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
CPP="${1:-target/visual/inspector/cpp}"
RUST=target/visual/inspector/rust
WIDTH="${WIDTH:-400}"
THEME="${THEME:-Flat}"

cargo build -q -p caspar-visual-inspector
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:95}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1200x4400x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

rm -rf "$RUST"
DISPLAY="$DISPLAY_NUMBER" WINIT_X11_SCALE_FACTOR=1 \
    target/debug/caspar-visual-inspector tests/visual/inspector/fixture.xml "$RUST" "$WIDTH" "$THEME" > /dev/null
rm -rf docs/visual/inspector
python3 tests/visual/inspector/compare.py "$CPP" "$RUST" docs/visual/inspector
