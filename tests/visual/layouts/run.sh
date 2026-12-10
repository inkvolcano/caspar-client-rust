#!/usr/bin/env bash
# Visual parity of the main window and dock layouts (item 376): every layout
# in scenes.txt (gen_scenes.py writes it) in the C++ and the Rust client, the
# three themes, 100 % and 250 %, side by side with a difference picture.
#
#   tests/visual/layouts/run.sh /path/to/casparcg-client [out-dir] [scene ...]
#
# Reuses tests/visual/window-chrome (capture.py, compare.py, its C++ build
# under oracle/smoke/build). out-dir defaults to target/visual/layouts and
# gets cpp/, rust/ and compare/ (compare/scores.txt). RUST_ONLY=1 keeps the
# cpp/ pictures of an earlier run. The pictures committed in
# docs/visual/layouts/ are a selection of compare/.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir] [scene ...]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
CHROME="$ROOT/tests/visual/window-chrome"
OUT="${2:-$ROOT/target/visual/layouts}"
shift $(( $# > 1 ? 2 : 1 ))
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)

# tools/layout-probe preloaded into the C++ client gives geometry.py its
# panel boxes.
mkdir -p "$OUT"
g++ -shared -fPIC -O1 -o "$OUT/libprobe.so" "$ROOT/tools/layout-probe/probe.cpp" $(pkg-config --cflags --libs Qt6Widgets)
export PROBE_LIB="$OUT/libprobe.so"

# 250 % of the 1460x950 window is 3650x2375.
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:95}"
Xvfb "$DISPLAY_NUMBER" -screen 0 3840x2400x24 -noreset > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

export DISPLAY="$DISPLAY_NUMBER" SCENES="$HERE/scenes.txt"
if [[ -z "${RUST_ONLY:-}" ]]; then
    python3 "$CHROME/capture.py" "$BUILD/Shell/casparcg-client" "$OUT/cpp" "$@"
fi
SETTLE=6 python3 "$CHROME/capture.py" "$ROOT/target/debug/caspar-client" "$OUT/rust" "$@"
python3 "$CHROME/compare.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare"
python3 "$HERE/geometry.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare/geometry.md"
tail -1 "$OUT/compare/geometry.md"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
echo "side-by-side pictures in $OUT/compare"
