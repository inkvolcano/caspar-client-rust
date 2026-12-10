#!/usr/bin/env bash
# The rundown panel's visual parity shots: both clients open fixture.xml
# under Xvfb, play the same keys (shoot.py's SCENES), and compare.py writes
# the side-by-side and difference images to docs/visual/rundown/.
#
#   tests/visual/rundown/shoot.sh CPP_BINARY [RUST_BINARY]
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

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1800x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

rm -rf "$WORK"
DISPLAY="$DISPLAY_NUMBER" python3 "$HERE/shoot.py" "$CPP" "$WORK/cpp"
# The Rust window's side panels take more room: 186 px more window gives a
# rundown as wide as the C++ one's at 1600 (1099 px rows).
DISPLAY="$DISPLAY_NUMBER" WINDOW_WIDTH="${RUST_WINDOW_WIDTH:-1786}" \
    python3 "$HERE/shoot.py" "$RUST" "$WORK/rust"
python3 "$HERE/compare.py" "$WORK/cpp" "$WORK/rust" "$OUT"
