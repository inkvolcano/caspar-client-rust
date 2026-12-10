#!/usr/bin/env bash
# Pictures of the original Live, Preview, Audio Levels and NDI panels and the
# Presenter View dialog, one per scene of tests/visual/media/fixture.txt.
#
#   oracle/visual_media/build.sh /path/to/casparcg-client [out-dir] [theme]
#
# Builds the original client's libraries with its own CMake and links
# media_visual.cpp against them (hook.cmake adds the target without touching
# the original's files), then renders every scene under Xvfb, one process
# each, into out-dir (default target/visual/media/cpp), Flat theme unless
# given; SCALE=2.5 for 250 %. SCENES="a b" renders only those scenes. Records the
# original's commit in tests/visual/media/ORIGINAL_COMMIT.
#
# Needs (Debian/Ubuntu): cmake ninja-build qt6-base-dev qt6-base-dev-tools
# qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite
# libboost-dev libboost-thread-dev libboost-chrono-dev libvlc-dev
# libvlccore-dev xvfb libxkbcommon-x11-0 gstreamer1.0-plugins-base
# gstreamer1.0-plugins-good, and the client's submodules
# (git submodule update --init). BUILD= reuses another build folder (the
# Inspector's oracle/visual_inspector/build works).
set -euo pipefail

CLIENT="${1:?usage: oracle/visual_media/build.sh /path/to/casparcg-client [out-dir] [theme]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${2:-$ROOT/target/visual/media/cpp}"
THEME="${3:-Flat}"
BUILD="${BUILD:-$HERE/build}"
FIXTURE="$ROOT/tests/visual/media/fixture.txt"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2> /dev/null | head -1 || true)"
mkdir -p "$BUILD"
# A folder configured before (any generator, with hook.cmake) is reused as it is.
if [ ! -f "$BUILD/CMakeCache.txt" ]; then
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
        -DCMAKE_PROJECT_Solution_INCLUDE="$HERE/hook.cmake" \
        ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$BUILD/cmake.log"
fi
cmake --build "$BUILD" --target media_visual -j"$(nproc)" > "$BUILD/build.log"
# Light is not in the original's CMake resources (known issue 51): read the
# stylesheets from the source tree when the resource is missing.
export STYLESHEETS="$CLIENT/src/Widgets/Stylesheets"
# SCALE=2.5 renders at 250 % (QT_SCALE_FACTOR); the pictures are in device pixels.
export QT_SCALE_FACTOR="${SCALE:-1}" QT_QPA_PLATFORM=xcb

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
Xvfb "$DISPLAY_NUMBER" -screen 0 3200x2400x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

rm -rf "$OUT"
mkdir -p "$OUT"
: > "$BUILD/run.log"
for scene in ${SCENES:-$(sed -n 's/^scene //p' "$FIXTURE")}; do
    HOME="$(mktemp -d)" DISPLAY="$DISPLAY_NUMBER" "$BUILD/media_visual" \
        "$FIXTURE" "$scene" "$OUT/$scene.png" "$THEME" 2>> "$BUILD/run.log"
done
git -C "$CLIENT" rev-parse HEAD > "$ROOT/tests/visual/media/ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$ROOT/tests/visual/media/ORIGINAL_COMMIT"
echo "C++ pictures in $OUT (original $(cat "$ROOT/tests/visual/media/ORIGINAL_COMMIT"))"
