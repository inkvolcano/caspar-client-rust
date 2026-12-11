#!/usr/bin/env bash
# The Rust Live, Preview, Audio Levels and NDI panels and the Presenter View
# dialog next to the C++ ones, for every scene of fixture.txt.
#
#   tests/visual/media/run.sh [cpp-dir]
#
# Renders the Rust pictures under Xvfb into target/visual/media/rust, then
# writes the side-by-side and difference pictures to docs/visual/media/ and
# prints the Markdown table for docs/visual/media.md. cpp-dir defaults to
# target/visual/media/cpp, which oracle/visual_media/build.sh writes.
#
# Needs: Xvfb, libxkbcommon-x11-0, python3 with Pillow (python3-pil).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
CPP="${1:-target/visual/media/cpp}"
RUST="${RUST:-target/visual/media/rust}"
OUT="${OUT:-docs/visual/media}"
THEME="${THEME:-Flat}"
FIXTURE=tests/visual/media/fixture.txt

cargo build -q -p caspar-visual-media
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:97}"
Xvfb "$DISPLAY_NUMBER" -screen 0 3200x2400x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

rm -rf "$RUST"
for scene in ${SCENES:-$(sed -n 's/^scene //p' "$FIXTURE")}; do
    DISPLAY="$DISPLAY_NUMBER" WINIT_X11_SCALE_FACTOR="${SCALE:-1}" \
        target/debug/caspar-visual-media "$FIXTURE" "$scene" "$RUST/$scene.png" "$THEME" > /dev/null
done
rm -rf "$OUT"
python3 tests/visual/media/compare.py "$CPP" "$RUST" "$OUT"
