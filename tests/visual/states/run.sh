#!/usr/bin/env bash
# Empty, error and first-start states (item 392): screenshot the C++ and the
# Rust client in every scene of capture.py, then put them side by side.
#
#   tests/visual/states/run.sh /path/to/casparcg-client [out-dir]
#
# Builds the C++ client as tests/visual/window-chrome/run.sh does (reusing
# oracle/smoke/build) and the Rust client (target/debug/caspar-client).
# out-dir defaults to target/visual/states and gets cpp/, rust/ and compare/.
# Each scene's <scene>.log is what that client printed; <scene>.nowindow or
# <scene>.nobox says it never showed the window or the box.
#
# Needs what oracle/smoke/build.sh needs (with gstreamer1.0-plugins-base and
# -good, or the C++ client crashes in its preview), imagemagick, xdotool and
# python3-pil. Run it as a user other than root for the read-only scene:
# root writes to a read-only database anyway.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
OUT="${2:-$ROOT/target/visual/states}"
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:95}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

export DISPLAY="$DISPLAY_NUMBER"
python3 "$HERE/capture.py" "$BUILD/Shell/casparcg-client" "$OUT/cpp"
python3 "$HERE/capture.py" "$ROOT/target/debug/caspar-client" "$OUT/rust"
python3 "$ROOT/tests/visual/window-chrome/compare.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
echo "side-by-side pictures in $OUT/compare"
