#!/usr/bin/env bash
# Pictures of the original Inspector, one per item of the visual fixture.
#
#   oracle/visual_inspector/build.sh /path/to/casparcg-client [out-dir] [width] [theme] [scenes]
#
# SCALE=2.5 renders at 250 % (QT_SCALE_FACTOR). With a scenes file
# (tests/visual/inspector/scenes.txt, with fixture tests/visual/inspector/states.xml
# as FIXTURE=...), one picture per scene instead of one per row.
#
# Builds the original client's libraries with its own CMake and links
# inspector_visual.cpp against them (hook.cmake adds the target without
# touching the original's files), then renders
# tests/visual/inspector/fixture.xml under Xvfb into out-dir (default
# target/visual/inspector/cpp), 400 px wide, Flat theme. Records the
# original's commit in tests/visual/inspector/ORIGINAL_COMMIT.
#
# Needs (Debian/Ubuntu): cmake ninja-build qt6-base-dev qt6-base-dev-tools
# qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite
# libboost-dev libboost-thread-dev libboost-chrono-dev libvlc-dev
# libvlccore-dev xvfb libxkbcommon-x11-0, and the client's submodules
# (git submodule update --init).
set -euo pipefail

CLIENT="${1:?usage: oracle/visual_inspector/build.sh /path/to/casparcg-client [out-dir] [width] [theme] [scenes]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${2:-$ROOT/target/visual/inspector/cpp}"
WIDTH="${3:-400}"
THEME="${4:-Flat}"
SCENES="${5:-}"
FIXTURE="${FIXTURE:-$ROOT/tests/visual/inspector/fixture.xml}"
SCALE="${SCALE:-1}"
BUILD="${BUILD:-$HERE/build}"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2> /dev/null | head -1 || true)"
mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DCMAKE_PROJECT_Solution_INCLUDE="$HERE/hook.cmake" \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$BUILD/cmake.log"
cmake --build "$BUILD" --target inspector_visual > "$BUILD/build.log"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:94}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1200x4400x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

rm -rf "$OUT"
STYLESHEETS="${STYLESHEETS:-$CLIENT/src/Widgets/Stylesheets}" HOME="$(mktemp -d)" DISPLAY="$DISPLAY_NUMBER" QT_SCALE_FACTOR="$SCALE" "$BUILD/inspector_visual" \
    "$FIXTURE" "$OUT" "$WIDTH" "$THEME" ${SCENES:+"$SCENES"} 2> "$BUILD/run.log"
git -C "$CLIENT" rev-parse HEAD > "$ROOT/tests/visual/inspector/ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$ROOT/tests/visual/inspector/ORIGINAL_COMMIT"
echo "C++ pictures in $OUT (original $(cat "$ROOT/tests/visual/inspector/ORIGINAL_COMMIT"))"
