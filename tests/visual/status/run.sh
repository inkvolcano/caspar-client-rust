#!/usr/bin/env bash
# Renders every fixture in tests/visual/status/fixtures with the C++ client's
# real panels (oracle/visual_status) and with the Rust panels as the shell
# hosts them (caspar-ui example visual_status), then writes side-by-side and
# difference images to docs/visual/status/. The C++ captures, and every text
# the C++ panel shows with its rectangle, are kept in golden/.
#
#   tests/visual/status/run.sh /path/to/casparcg-client
#
# Needs what oracle/smoke/build.sh needs to build the client (cmake, Qt 6,
# boost, libvlc), plus xvfb, imagemagick and faketime (Debian/Ubuntu
# packages). The C++ build is cached in target/visual/cpp.
#
# THEMES, SCALES and FIXTURES (a glob) narrow the sweep, e.g.
#   THEMES=Curve SCALES=2.5 FIXTURES='server-*' tests/visual/status/run.sh ...
#
# VISUAL_STATUS_CPP_ONLY=1 renders only the C++ side into golden/ (no Rust
# build, no side-by-side pictures): oracle/visual_status/build.sh, which the
# oracle nightly runs, uses that.
set -euo pipefail

CLIENT="$(cd "${1:?usage: tests/visual/status/run.sh /path/to/casparcg-client}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
BUILD="$ROOT/target/visual/cpp"
OUT="$ROOT/target/visual/status"
DOCS="$ROOT/docs/visual/status"
mkdir -p "$BUILD" "$OUT" "$DOCS"

if [ ! -f "$CLIENT/lib/oscpack/osc/OscTypes.h" ]; then
    git -C "$CLIENT" submodule update --init lib/oscpack
fi
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DCMAKE_PROJECT_Solution_INCLUDE="$ROOT/oracle/visual_status/hook.cmake" > "$BUILD/cmake.log"
cmake --build "$BUILD" --target visual_status > "$BUILD/build.log"
CPP_ONLY="${VISUAL_STATUS_CPP_ONLY:-}"
[ -n "$CPP_ONLY" ] || (cd "$ROOT" && cargo build -q -p caspar-ui --example visual_status)

PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
python3 "$ROOT/oracle/smoke/fake_server.py" "$PORT" "$OUT/fake-server.log" > /dev/null &
SERVER=$!
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:93}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $SERVER $XVFB 2> /dev/null || true' EXIT
sleep 1

FAKETIME_LIB=$(find /usr/lib -name libfaketime.so.1 | head -n 1)
# The sweep: every fixture in each theme and at each scale. Flat at 100 % is
# the golden capture and docs/visual/status/<fixture>-side.png; the rest go to
# docs/visual/status/sweep/<fixture>-<theme>-<scale>.png, with a summary table
# (docs/visual/status/sweep.md). THEMES="Flat" SCALES="1" keeps it to one.
# The C++-only run (the oracle nightly's goldens) needs Flat at 100 % only.
if [ -n "$CPP_ONLY" ]; then
    THEMES="${THEMES:-Flat}"
    SCALES="${SCALES:-1}"
fi
THEMES="${THEMES:-Flat Curve Light}"
SCALES="${SCALES:-1 2.5}"
FIXTURES="${FIXTURES:-*}"
# The CMake build leaves Light out of the C++ resources (known issue 54).
export STYLESHEETS="$CLIENT/src/Widgets/Stylesheets"
mkdir -p "$DOCS/sweep"
SUMMARY="$OUT/sweep.tsv"
: > "$SUMMARY"
for fixture in "$HERE"/fixtures/$FIXTURES.fixture; do
    name=$(basename "$fixture" .fixture)
    now=$(sed -n 's/^now *| *\([0-9-]*\)T\([0-9:]*\)Z.*/\1 \2/p' "$fixture")
    for theme in $THEMES; do
        for scale in $SCALES; do
            if [ "$theme" = Flat ] && [ "$scale" = 1 ]; then
                tag="$name"
            else
                tag="$name-$theme-$scale"
            fi
            # The C++ panels read the wall clock: frozen at the fixture's time,
            # while Qt's timers (monotonic) keep running. QT_SCALE_FACTOR is
            # Windows' display scaling for Qt; WINIT_X11_SCALE_FACTOR the same
            # for the Rust window.
            HOME="$OUT/home" TZ=UTC QT_QPA_PLATFORM=offscreen FAKE_SERVER_PORT="$PORT" \
                VISUAL_THEME="$theme" QT_SCALE_FACTOR="$scale" VISUAL_HEIGHT_OUT="$OUT/$tag.height" \
                LD_PRELOAD="$FAKETIME_LIB" FAKETIME="$now" FAKETIME_DONT_FAKE_MONOTONIC=1 \
                "$BUILD/visual_status" "$fixture" "$OUT/$tag-cpp.png" "$OUT/$tag-cpp.txt" 2> "$OUT/$tag-cpp.log"
            if [ "$tag" = "$name" ]; then
                mkdir -p "$HERE/golden"
                cp "$OUT/$tag-cpp.png" "$HERE/golden/$name.png"
                cp "$OUT/$tag-cpp.txt" "$HERE/golden/$name.txt"
            fi
            if [ -n "$CPP_ONLY" ]; then
                echo "$tag: $OUT/$tag-cpp.png"
                continue
            fi
            # `size | <w> | hint`: the height the C++ panel asked for.
            height=$(cat "$OUT/$tag.height" 2> /dev/null || true)
            rm -f "$OUT/$tag.height"
            HOME="$OUT/home" DISPLAY="$DISPLAY_NUMBER" TZ=UTC VISUAL_THEME="$theme" WINIT_X11_SCALE_FACTOR="$scale" \
                VISUAL_HEIGHT="$height" \
                "$ROOT/target/debug/examples/visual_status" "$fixture" "$OUT/$tag-rust.ppm" 2> "$OUT/$tag-rust.log"
            convert "$OUT/$tag-rust.ppm" "$OUT/$tag-rust.png"
            differing=$(compare -metric AE -fuzz 10% "$OUT/$tag-cpp.png" "$OUT/$tag-rust.png" \
                -highlight-color red -lowlight-color '#222' "$OUT/$tag-diff.png" 2>&1 > /dev/null | cut -d' ' -f1 || true)
            total=$(identify -format '%[fx:w*h]' "$OUT/$tag-cpp.png")
            side="$DOCS/sweep/$tag.png"
            [ "$tag" = "$name" ] && side="$DOCS/$name-side.png"
            montage -background '#666' -fill white -pointsize 11 -label '%t' \
                "$OUT/$tag-cpp.png" "$OUT/$tag-rust.png" "$OUT/$tag-diff.png" -tile 3x -geometry +6+6 "$side"
            # The sweep's pictures in 256 colours: a third of the size.
            [ "$tag" = "$name" ] || convert "$side" -colors 256 "PNG8:$side"
            printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$theme" "$scale" "$differing" "$total" \
                "${side#"$ROOT/docs/visual/"}" >> "$SUMMARY"
            echo "$tag: $side"
        done
    done
done
if [ -z "$CPP_ONLY" ]; then
    python3 -I "$HERE/summary.py" "$SUMMARY" > "$DOCS/../status-sweep.md"
fi
git -C "$CLIENT" rev-parse HEAD > "$HERE/golden/ORIGINAL_COMMIT" 2> /dev/null || echo unknown > "$HERE/golden/ORIGINAL_COMMIT"
