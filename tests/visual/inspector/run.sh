#!/usr/bin/env bash
# The Rust Inspector next to the C++ one, for every item of fixture.xml.
#
#   tests/visual/inspector/run.sh [cpp-dir]
#
# SCALE=2.5 renders at 250 % (WINIT_X11_SCALE_FACTOR, as QT_SCALE_FACTOR on the
# C++ side). SCENES=tests/visual/inspector/scenes.txt FIXTURE=tests/visual/inspector/states.xml
# takes one picture per scene. RUST=, DOCS= override the output folders.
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
RUST="${RUST:-target/visual/inspector/rust}"
DOCS="${DOCS:-docs/visual/inspector}"
WIDTH="${WIDTH:-400}"
THEME="${THEME:-Flat}"
SCALE="${SCALE:-1}"
SCENES="${SCENES:-}"
FIXTURE="${FIXTURE:-tests/visual/inspector/fixture.xml}"
# Window height in points: at 250 % less, so the picture fits a GL texture.
HEIGHT="$(python3 -c "print(int(min(4000, 8000 / $SCALE)))")"

cargo build -q -p caspar-visual-inspector
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:95}"
Xvfb "$DISPLAY_NUMBER" -screen 0 "$(python3 -c "print(int(1200 * $SCALE))")x8200x24" > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

rm -rf "$RUST"
DISPLAY="$DISPLAY_NUMBER" WINIT_X11_SCALE_FACTOR="$SCALE" HEIGHT="$HEIGHT" \
    target/debug/caspar-visual-inspector "$FIXTURE" "$RUST" "$WIDTH" "$THEME" ${SCENES:+"$SCENES"} > /dev/null
rm -rf "$DOCS"
python3 tests/visual/inspector/compare.py "$CPP" "$RUST" "$DOCS"
