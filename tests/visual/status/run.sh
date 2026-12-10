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
for fixture in "$HERE"/fixtures/*.fixture; do
    name=$(basename "$fixture" .fixture)
    now=$(sed -n 's/^now *| *\([0-9-]*\)T\([0-9:]*\)Z.*/\1 \2/p' "$fixture")
    # The C++ panels read the wall clock: frozen at the fixture's time, while
    # Qt's timers (monotonic) keep running.
    HOME="$OUT/home" TZ=UTC QT_QPA_PLATFORM=offscreen FAKE_SERVER_PORT="$PORT" \
        LD_PRELOAD="$FAKETIME_LIB" FAKETIME="$now" FAKETIME_DONT_FAKE_MONOTONIC=1 \
        "$BUILD/visual_status" "$fixture" "$OUT/$name-cpp.png" "$OUT/$name-cpp.txt" 2> "$OUT/$name-cpp.log"
    mkdir -p "$HERE/golden"
    cp "$OUT/$name-cpp.png" "$HERE/golden/$name.png"
    cp "$OUT/$name-cpp.txt" "$HERE/golden/$name.txt"
    if [ -n "$CPP_ONLY" ]; then
        echo "$name: $HERE/golden/$name.png"
        continue
    fi
    DISPLAY="$DISPLAY_NUMBER" TZ=UTC "$ROOT/target/debug/examples/visual_status" "$fixture" "$OUT/$name-rust.ppm" \
        2> "$OUT/$name-rust.log"
    convert "$OUT/$name-rust.ppm" "$OUT/$name-rust.png"
    compare -fuzz 10% "$OUT/$name-cpp.png" "$OUT/$name-rust.png" -highlight-color red -lowlight-color '#222' \
        "$OUT/$name-diff.png" 2> /dev/null || true
    montage -background '#666' -fill white -pointsize 11 -label '%t' \
        "$OUT/$name-cpp.png" "$OUT/$name-rust.png" "$OUT/$name-diff.png" -tile 3x -geometry +6+6 "$DOCS/$name-side.png"
    echo "$name: $DOCS/$name-side.png"
done
git -C "$CLIENT" rev-parse HEAD > "$HERE/golden/ORIGINAL_COMMIT" 2> /dev/null || echo unknown > "$HERE/golden/ORIGINAL_COMMIT"
