#!/usr/bin/env bash
# Visual parity of every menu (item 382): the menu bar's menus and submenus,
# the right-click menus and the panels' ≡ menus, C++ client next to Rust.
#
#   tests/visual/menus/run.sh /path/to/casparcg-client [out-dir]
#
# Builds both clients as tests/visual/window-chrome/run.sh does (the C++
# CMake build under oracle/smoke/build is reused when it is there), runs
# capture.py on each on its own Xvfb screen, then window-chrome's
# compare.py. out-dir defaults to target/visual/menus and gets cpp/, rust/
# and compare/. The pictures in docs/visual/menus/ are a selection of compare/.
#
# Needs what oracle/smoke/build.sh needs, plus imagemagick (import),
# xdotool and python3-pil.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
OUT="${2:-$ROOT/target/visual/menus}"
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)

# One screen per client, so both run at once.
Xvfb :94 -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 &
X1=$!
Xvfb :93 -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 &
X2=$!
trap 'kill $X1 $X2 2> /dev/null || true' EXIT
sleep 1

DISPLAY=:94 python3 "$HERE/capture.py" "$BUILD/Shell/casparcg-client" "$OUT/cpp" &
CPP=$!
DISPLAY=:93 SETTLE=6 python3 "$HERE/capture.py" "$ROOT/target/debug/caspar-client" "$OUT/rust"
wait $CPP
python3 "$ROOT/tests/visual/window-chrome/compare.py" "$OUT/cpp" "$OUT/rust" "$OUT/compare"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
echo "side-by-side pictures in $OUT/compare"
