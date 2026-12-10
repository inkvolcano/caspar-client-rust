#!/usr/bin/env bash
# The bus differential oracle (work item 350): the original's EventManager,
# DeviceManager and LibraryManager driven through random cases of bus events
# and server replies.
#
#   oracle/bus_differential/build.sh <casparcg-client checkout> [extra cases]
#
# Builds the original client's libraries with its own CMake and links
# bus_oracle.cpp against them (hook.cmake adds the target without touching
# the original's files), into oracle/bus_differential/build/bus_oracle. Then
# has crates/caspar-core/tests/bus_differential.rs write its cases (fixed
# seed), runs each through the oracle (one process per case: the managers are
# process-wide singletons), and commits the C++ transcripts as
# crates/caspar-core/tests/golden/bus_differential.{cases,transcript}.gz.
# `cargo test -p caspar-core --test bus_differential` then holds the port to
# them without Qt.
#
# With a second argument N, it then also runs N fresh random cases (new seed
# every run) live against the C++ binary and fails on the first difference.
#
# Needs what oracle/autoplay needs (Debian/Ubuntu): cmake ninja-build
# qt6-base-dev qt6-base-dev-tools qt6-base-private-dev qt6-5compat-dev
# qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite libboost-dev
# libboost-thread-dev libboost-chrono-dev libvlc-dev libvlccore-dev, and the
# client's submodules. No display: Qt's offscreen platform. The first build
# takes about 15 minutes on four cores (ccache makes the next one quick).
set -euo pipefail

CLIENT="${1:?usage: oracle/bus_differential/build.sh /path/to/casparcg-client [extra cases]}"
CLIENT="$(cd "$CLIENT" && pwd)"
EXTRA="${2:-0}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${BUILD:-$HERE/build}"
GOLDEN="$ROOT/crates/caspar-core/tests/golden"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2> /dev/null | head -1 || true)"
mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DCMAKE_PROJECT_Solution_INCLUDE="$HERE/hook.cmake" \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$BUILD/cmake.log"
cmake --build "$BUILD" --target bus_oracle > "$BUILD/build.log"
ORACLE="$BUILD/bus_oracle"
echo "oracle: $ORACLE"
export QT_QPA_PLATFORM=offscreen

CASES="$BUILD/bus_differential.cases"
(cd "$ROOT" && BUS_DIFF_WRITE="$CASES" cargo test -q -p caspar-core --test bus_differential \
    -- --ignored --exact write_the_cases)

TRANSCRIPT="$BUILD/bus_differential.transcript"
: > "$TRANSCRIPT"
grep '^case ' "$CASES" | cut -c6- > "$BUILD/names"
# Each case in its own process, four at a time, then put back in order.
rm -rf "$BUILD/out" && mkdir -p "$BUILD/out"
xargs -a "$BUILD/names" -d '\n' -P "$(nproc)" -I{} sh -c \
    '"$0" "$1" "$2" > "$3/$2.txt"' "$ORACLE" "$CASES" {} "$BUILD/out"
while IFS= read -r name; do
    printf '=== %s\n' "$name" >> "$TRANSCRIPT"
    cat "$BUILD/out/$name.txt" >> "$TRANSCRIPT"
done < "$BUILD/names"

gzip -9 -n -c "$CASES" > "$GOLDEN/bus_differential.cases.gz"
gzip -9 -n -c "$TRANSCRIPT" > "$GOLDEN/bus_differential.transcript.gz"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/bus_differential.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$GOLDEN/bus_differential.ORIGINAL_COMMIT"
echo "C++ transcripts written from $(cat "$GOLDEN/bus_differential.ORIGINAL_COMMIT")"

(cd "$ROOT" && cargo test -q -p caspar-core --test bus_differential)

if [ "$EXTRA" -gt 0 ]; then
    (cd "$ROOT" && BUS_DIFF_ORACLE="$ORACLE" BUS_DIFF_CASES="$EXTRA" \
        cargo test -q -p caspar-core --test bus_differential -- --exact live_random_cases --nocapture)
fi
