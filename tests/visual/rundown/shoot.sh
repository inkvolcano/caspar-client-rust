#!/usr/bin/env bash
# The rundown panel's visual parity shots: both clients open fixture.xml
# under Xvfb, take the same steps (shoot.py's SCENES), and compare.py writes
# the side-by-side and difference images to docs/visual/rundown/.
#
#   tests/visual/rundown/shoot.sh CPP_BINARY [RUST_BINARY]
#
# Every scene is shot in each theme (THEMES, default "Flat Curve Light") at
# each scale (SCALES, default "1 2.5": QT_SCALE_FACTOR for the C++ client,
# WINIT_X11_SCALE_FACTOR for the Rust one). The pictures of theme T at scale S
# go to docs/visual/rundown/<T>-<S>/ (Flat at 1 straight into
# docs/visual/rundown/, as before item 377).
#
# CPP_BINARY is Shell/casparcg-client of a CMake build of the original (see
# oracle/smoke/build.sh for building it and the packages it needs); the Rust
# binary defaults to target/debug/caspar-client. Needs xvfb, xdotool,
# imagemagick (import), libfaketime, python3 with Pillow.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
CPP="${1:?usage: shoot.sh CPP_BINARY [RUST_BINARY]}"
RUST="${2:-$ROOT/target/debug/caspar-client}"
WORK="${WORK:-$ROOT/target/visual/rundown}"
OUT="$ROOT/docs/visual/rundown"
THEMES="${THEMES:-Flat Curve Light}"
SCALES="${SCALES:-1 2.5}"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
# Big enough for the Rust window at 250 %.
Xvfb "$DISPLAY_NUMBER" -screen 0 4600x2600x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

rm -rf "$WORK"
for theme in $THEMES; do
    for scale in $SCALES; do
        dir="$theme-$scale"
        out="$OUT/$dir"
        if [ "$dir" = "Flat-1" ]; then out="$OUT"; fi
        echo "== $theme at $scale"
        DISPLAY="$DISPLAY_NUMBER" THEME="$theme" SCALE="$scale" \
            python3 "$HERE/shoot.py" "$CPP" "$WORK/$dir/cpp"
        # The Rust window's side panels take more room: 186 px more window
        # gives a rundown as wide as the C++ one's at 1600 (1099 px rows).
        DISPLAY="$DISPLAY_NUMBER" THEME="$theme" SCALE="$scale" \
            WINDOW_WIDTH="${RUST_WINDOW_WIDTH:-1786}" \
            python3 "$HERE/shoot.py" "$RUST" "$WORK/$dir/rust"
        SCALE="$scale" python3 "$HERE/compare.py" "$WORK/$dir/cpp" "$WORK/$dir/rust" "$out" \
            | tee "$WORK/$dir/summary.txt"
    done
done
