#!/usr/bin/env bash
# Build the autoplay timeline oracle and write the golden files the port's
# timeline test compares against.
#
#   oracle/autoplay/build.sh /path/to/casparcg-client [--no-golden]
#
# Builds the original client's libraries with its own CMake and links
# autoplay_oracle.cpp against them (hook.cmake adds the target without
# touching the original's files), into oracle/autoplay/build/autoplay_oracle.
# Then, unless --no-golden, has crates/caspar-onair/tests/timeline_oracle.rs
# write tests/golden/timeline.cases (its generator, fixed seed) and the
# oracle's transcript of them, tests/golden/timeline.transcript (and the
# edit-on-air matrix's tests/golden/edits.{cases,transcript}, the random
# shows' tests/golden/shows.{cases,transcript} (work item 348), and the
# server-restart cases' tests/golden/restart.*), and records the original's
# commit in tests/golden/{timeline,restart}.ORIGINAL_COMMIT.
#
# Needs (Debian/Ubuntu): cmake ninja-build qt6-base-dev qt6-base-dev-tools
# qt6-base-private-dev qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev
# libqt6sql6-sqlite libboost-dev libboost-thread-dev libboost-chrono-dev
# libvlc-dev libvlccore-dev libxkbcommon-x11-0, and the client's submodules
# (git submodule update --init). No display: it runs on Qt's offscreen
# platform. The first build takes about 15 minutes on four cores.
set -euo pipefail

CLIENT="${1:?usage: oracle/autoplay/build.sh /path/to/casparcg-client [--no-golden]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${BUILD:-$HERE/build}"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2> /dev/null | head -1 || true)"
mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DCMAKE_PROJECT_Solution_INCLUDE="$HERE/hook.cmake" \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$BUILD/cmake.log" 2>&1 \
    || { tail -n 60 "$BUILD/cmake.log"; echo "cmake failed: $BUILD/cmake.log" >&2; exit 1; }
cmake --build "$BUILD" --target autoplay_oracle > "$BUILD/build.log" 2>&1 \
    || { tail -n 80 "$BUILD/build.log"; echo "build failed: $BUILD/build.log" >&2; exit 1; }
echo "oracle: $BUILD/autoplay_oracle"

if [ "${2:-}" = "--no-golden" ]; then
    exit 0
fi

AUTOPLAY_ORACLE="$BUILD/autoplay_oracle" cargo test --manifest-path "$ROOT/Cargo.toml" \
    -p caspar-onair --test timeline_oracle regenerate_golden -- --ignored --exact
AUTOPLAY_ORACLE="$BUILD/autoplay_oracle" cargo test --manifest-path "$ROOT/Cargo.toml" \
    -p caspar-onair --test timeline_oracle shows::regenerate_golden_shows -- --ignored --exact
GOLDEN="$ROOT/crates/caspar-onair/tests/golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/timeline.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$GOLDEN/timeline.ORIGINAL_COMMIT"
cp "$GOLDEN/timeline.ORIGINAL_COMMIT" "$GOLDEN/restart.ORIGINAL_COMMIT"
echo "timeline golden files written from $(cat "$GOLDEN/timeline.ORIGINAL_COMMIT")"
