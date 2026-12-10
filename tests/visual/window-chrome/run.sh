#!/usr/bin/env bash
# Visual parity of the main window chrome (item 188): screenshot the C++ and
# the Rust client on the same data in every scene of scenes.txt, then put
# them side by side with a difference image.
#
#   tests/visual/window-chrome/run.sh /path/to/casparcg-client [out-dir]
#
# Builds the C++ client the way oracle/smoke/build.sh does (its CMake build
# under oracle/smoke/build is reused when it is there) and the Rust client
# (target/debug/caspar-client). out-dir defaults to target/visual/window-chrome
# and gets cpp/, rust/ and compare/ (compare/scores.txt has the share of
# pixels that differ per scene). The pictures committed in
# docs/visual/window-chrome/ are a selection of compare/.
#
# Needs what oracle/smoke/build.sh needs, plus imagemagick (import) and
# python3-pil.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
OUT="${2:-$ROOT/target/visual/window-chrome}"
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

export DISPLAY="$DISPLAY_NUMBER"
python3 "$HERE/capture.py" "$BUILD/Shell/casparcg-client" "$OUT/cpp"
SETTLE=6 python3 "$HERE/capture.py" "$ROOT/target/debug/caspar-client" "$OUT/rust"
python3 "$HERE/compare.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
echo "side-by-side pictures in $OUT/compare"
