#!/usr/bin/env bash
# Builds the Library refresh harness against the original client and writes
# the golden transcript (work item 427).
#
#   oracle/library_refresh/build.sh <casparcg-client> [build-dir]
#
# Uses the same CMake build of the client's `shell` target as
# oracle/library_differential (pass its build dir to reuse it): harness.cpp
# is compiled with that target's flags and linked with its objects in place
# of Main.cpp. Then the harness runs script.txt and its transcript is written
# to crates/caspar-panel-library/tests/golden/library_refresh.golden, which
# src/refresh_tests.rs compares the Rust panel with on every pull request.
#
# Needs what the full client needs on Linux (see
# oracle/library_differential/build.sh) and QT_QPA_PLATFORM=offscreen
# without a display.
set -euo pipefail

CLIENT="$(cd "${1:?usage: oracle/library_refresh/build.sh <casparcg-client> [build-dir]}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${2:-$ROOT/oracle/build/library_differential/cpp}"
OUT="$ROOT/oracle/build/library_refresh"
GOLDEN="$ROOT/crates/caspar-panel-library/tests/golden/library_refresh.golden"
mkdir -p "$BUILD" "$OUT"
BUILD="$(cd "$BUILD" && pwd)"

git -C "$CLIENT" submodule update --init >/dev/null 2>&1 || true

if [ ! -f "$BUILD/Makefile" ]; then
    vlccore=$(ls /usr/lib/*/libvlccore.so.* 2>/dev/null | head -1)
    cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release \
        ${vlccore:+-DLIBVLCCORE_LIBRARY=$vlccore} >"$BUILD/cmake.log"
fi
make -C "$BUILD" -j"$(nproc)" shell >"$BUILD/make.log"

dir="$BUILD/Shell/CMakeFiles/shell.dir"
flags() { sed -n "s/^$1 = //p" "$dir/flags.make"; }
# shellcheck disable=SC2046
eval g++ $(flags CXX_DEFINES) $(flags CXX_INCLUDES) $(flags CXX_FLAGS) \
    -I"$CLIENT/src/Shell" -I"$CLIENT/src/Widgets" -I"$CLIENT/src/Common" \
    -c "$HERE/harness.cpp" -o "$BUILD/library_refresh.o"
link=$(cat "$dir/link.txt")
link=${link//CMakeFiles\/shell.dir\/Main.cpp.o/$BUILD/library_refresh.o}
link=$(sed -E 's/ -o [^ ]+/ -o __OUT__/' <<<"$link")
link=${link//__OUT__/$OUT/harness}
(cd "$BUILD/Shell" && eval "$link")
echo "harness: $OUT/harness"

export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
HOME="$work" "$OUT/harness" "$HERE/script.txt" >"$GOLDEN"
git -C "$CLIENT" rev-parse HEAD >"${GOLDEN%.golden}.ORIGINAL_COMMIT" 2>/dev/null || echo unknown >"${GOLDEN%.golden}.ORIGINAL_COMMIT"
echo "library refresh: golden written from $(cat "${GOLDEN%.golden}.ORIGINAL_COMMIT")"
