#!/usr/bin/env bash
# The main window from its minimum size to 4K (item 409): every layout in
# gen_scenes.py on 1280x720, 1920x1080, 2560x1440 and 3840x2160 screens at
# 100 % and 250 %, and at the C++ window's minimum size, in the C++ and the
# Rust client, side by side, with each column and panel box compared.
#
#   tests/visual/window-sizes/run.sh /path/to/casparcg-client [out-dir] [scene ...]
#
# Reuses tests/visual/window-chrome (capture.py, compare.py, the C++ build
# under oracle/smoke/build) and tests/visual/layouts/geometry.py. Each screen
# is its own Xvfb, because the C++ layout scales its side columns to the
# screen's available height (MainWindow::panelColumnScale). out-dir defaults
# to target/visual/window-sizes and gets cpp/, rust/, compare/ and
# compare/sizes.md. RUST_ONLY=1 keeps the C++ pictures of an earlier run.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir] [scene ...]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
CHROME="$ROOT/tests/visual/window-chrome"
OUT="${2:-$ROOT/target/visual/window-sizes}"
shift $(( $# > 1 ? 2 : 1 ))
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)

mkdir -p "$OUT/cpp" "$OUT/rust"
g++ -shared -fPIC -O1 -o "$OUT/libprobe.so" "$ROOT/tools/layout-probe/probe.cpp" $(pkg-config --cflags --libs Qt6Widgets)
export PROBE_LIB="$OUT/libprobe.so"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:94}"

# shoot SCREEN SCENE_FILE: both clients on an Xvfb of that size.
shoot() {
    local screen="$1" scenes="$2"
    shift 2
    Xvfb "$DISPLAY_NUMBER" -screen 0 "${screen}x24" -noreset > /dev/null 2>&1 &
    local xvfb=$!
    sleep 1
    export DISPLAY="$DISPLAY_NUMBER" SCENES="$scenes"
    if [[ -z "${RUST_ONLY:-}" ]]; then
        python3 "$CHROME/capture.py" "$BUILD/Shell/casparcg-client" "$OUT/cpp" "$@" || true
    fi
    SETTLE=6 python3 "$CHROME/capture.py" "$ROOT/target/debug/caspar-client" "$OUT/rust" "$@" || true
    kill "$xvfb" 2> /dev/null || true
    wait "$xvfb" 2> /dev/null || true
}

ONLY=("$@")
for screen in $(python3 "$HERE/gen_scenes.py" screens); do
    python3 "$HERE/gen_scenes.py" "$screen" > "$OUT/scenes-$screen.txt"
    shoot "$screen" "$OUT/scenes-$screen.txt" "${ONLY[@]}"
done
# The minimum sizes come from the C++ logs of the biggest screen.
python3 "$HERE/gen_scenes.py" min "$OUT/cpp" > "$OUT/scenes-min.txt"
shoot 3840x2400 "$OUT/scenes-min.txt" "${ONLY[@]}"

python3 "$CHROME/compare.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare"
python3 "$HERE/sizes.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare/sizes.md"
tail -1 "$OUT/compare/sizes.md"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
echo "side-by-side pictures in $OUT/compare"
