#!/usr/bin/env bash
# The Clock and Duration panels, C++ against Rust, in the three themes at
# 100 % and 250 % and at every panel size the fixtures give (work item 429).
# Uses the status panels' harness (tests/visual/status/run.sh builds it):
# the C++ widgets through oracle/visual_status, the Rust panels through the
# caspar-ui visual_status example. Writes docs/visual/clocks/<fixture>-
# <theme>-<scale>.png (C++, Rust, difference) and the table in
# docs/visual/clocks-sweep.md (docs/visual/clocks.md is the notes page).
#
#   tests/visual/clocks/run.sh /path/to/casparcg-client
#
# THEMES, SCALES and FIXTURES (a glob over tests/visual/status/fixtures)
# narrow it, e.g. THEMES=Light SCALES=2.5 FIXTURES='clock-*'.
set -euo pipefail

CLIENT="$(cd "${1:?usage: tests/visual/clocks/run.sh /path/to/casparcg-client}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
BUILD="$ROOT/target/visual/cpp"
OUT="$ROOT/target/visual/clocks"
DOCS="$ROOT/docs/visual/clocks"
FIXTURES_DIR="$ROOT/tests/visual/status/fixtures"
THEMES="${THEMES:-Flat Curve Light}"
SCALES="${SCALES:-1 2.5}"
FIXTURES="${FIXTURES:-clock* duration*}"
mkdir -p "$BUILD" "$OUT" "$DOCS"

if [ ! -f "$CLIENT/lib/oscpack/osc/OscTypes.h" ]; then
    git -C "$CLIENT" submodule update --init lib/oscpack
fi
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DCMAKE_PROJECT_Solution_INCLUDE="$ROOT/oracle/visual_status/hook.cmake" > "$BUILD/cmake.log"
cmake --build "$BUILD" --target visual_status > "$BUILD/build.log"
(cd "$ROOT" && cargo build -q -p caspar-ui --example visual_status)

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:94}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

# The client's CMake build leaves Light out of its resources (known issue 54).
export STYLESHEETS="$CLIENT/src/Widgets/Stylesheets"
FAKETIME_LIB=$(find /usr/lib -name libfaketime.so.1 | head -n 1)
TABLE="$OUT/table.tsv"
: > "$TABLE"
# The patterns are split on spaces but only globbed in the fixtures folder.
set -f
patterns=($FIXTURES)
set +f
for pattern in "${patterns[@]}"; do
    for fixture in "$FIXTURES_DIR"/$pattern.fixture; do
        if [ ! -e "$fixture" ]; then
            echo "no fixture matches $pattern" >&2
            continue
        fi
        name=$(basename "$fixture" .fixture)
        now=$(sed -n 's/^now *| *\([0-9-]*\)T\([0-9:]*\)Z.*/\1 \2/p' "$fixture")
        for theme in $THEMES; do
            for scale in $SCALES; do
                tag="$name-$theme-$scale"
                # The wall clock frozen at the fixture's time; Qt's timers
                # (monotonic) keep running. QT_SCALE_FACTOR and
                # WINIT_X11_SCALE_FACTOR are the display scaling.
                HOME="$OUT/home" TZ=UTC QT_QPA_PLATFORM=offscreen VISUAL_THEME="$theme" \
                    QT_SCALE_FACTOR="$scale" LD_PRELOAD="$FAKETIME_LIB" FAKETIME="$now" \
                    FAKETIME_DONT_FAKE_MONOTONIC=1 \
                    "$BUILD/visual_status" "$fixture" "$OUT/$tag-cpp.png" "$OUT/$tag-cpp.txt" 2> "$OUT/$tag-cpp.log"
                HOME="$OUT/home" DISPLAY="$DISPLAY_NUMBER" TZ=UTC VISUAL_THEME="$theme" \
                    WINIT_X11_SCALE_FACTOR="$scale" \
                    "$ROOT/target/debug/examples/visual_status" "$fixture" "$OUT/$tag-rust.ppm" 2> "$OUT/$tag-rust.log"
                convert "$OUT/$tag-rust.ppm" "$OUT/$tag-rust.png"
                differing=$(compare -metric AE -fuzz 10% "$OUT/$tag-cpp.png" "$OUT/$tag-rust.png" \
                    -highlight-color red -lowlight-color '#222' "$OUT/$tag-diff.png" 2>&1 > /dev/null | cut -d' ' -f1 || true)
                total=$(identify -format '%[fx:w*h]' "$OUT/$tag-cpp.png")
                montage -background '#666' -fill white -pointsize 11 -label '%t' \
                    "$OUT/$tag-cpp.png" "$OUT/$tag-rust.png" "$OUT/$tag-diff.png" -tile 3x -geometry +6+6 \
                    "PNG8:$DOCS/$tag.png"
                printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$theme" "$scale" "$differing" "$total" >> "$TABLE"
                echo "$tag: $differing of $total"
            done
        done
    done
done
python3 -I "$HERE/table.py" "$TABLE" > "$ROOT/docs/visual/clocks-sweep.md"
