#!/usr/bin/env bash
# Builds the Library differential harness against the original client and
# regenerates the committed golden transcripts (work item 366).
#
#   oracle/library_differential/build.sh <casparcg-client> [build-dir]
#
# Builds the client's own `shell` target with CMake (as the visual-parity
# harnesses do, tests/visual/library/cpp/build-cpp.sh), compiles harness.cpp
# with that target's flags and links it with the target's objects in place of
# Main.cpp. The harness lands at oracle/build/library_differential/harness;
# the nightly points LIBRARY_ORACLE at it for fresh random seeds.
#
# Then every case in crates/caspar-panel-library/tests/differential/cases/
# is run and its transcript written next to it (NNN.golden). Those are what
# the Rust test compares with on every pull request, without the C++.
#
# Needs what the full client needs on Linux (qt6-base-dev, qt6-5compat-dev,
# qt6-multimedia-dev, qt6-websockets-dev, qt6-webengine-dev, libvlc-dev,
# libboost-*-dev, cmake) and QT_QPA_PLATFORM=offscreen without a display.
set -euo pipefail

CLIENT="$(cd "${1:?usage: oracle/library_differential/build.sh <casparcg-client> [build-dir]}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${2:-$ROOT/oracle/build/library_differential/cpp}"
OUT="$ROOT/oracle/build/library_differential"
CASES="$ROOT/crates/caspar-panel-library/tests/differential/cases"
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
    -c "$HERE/harness.cpp" -o "$BUILD/library_differential.o"
# The shell's own link line, with Main.cpp.o swapped for the harness.
link=$(cat "$dir/link.txt")
link=${link//CMakeFiles\/shell.dir\/Main.cpp.o/$BUILD/library_differential.o}
link=$(sed -E 's/ -o [^ ]+/ -o __OUT__/' <<<"$link")
link=${link//__OUT__/$OUT/harness}
(cd "$BUILD/Shell" && eval "$link")
echo "harness: $OUT/harness"

# The committed cases' transcripts.
export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}"
# Both sides run in the same zone (dates are read in local time).
export TZ=Europe/Amsterdam
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
count=0
for case in "$CASES"/*.case; do
    [ -e "$case" ] || continue
    cp "$case" "$work/case"
    HOME="$work" "$OUT/harness" "$work/case" >"${case%.case}.golden" 2>"$work/stderr" || {
        echo "harness failed on $case:" >&2
        cat "$work/stderr" >&2
        exit 1
    }
    count=$((count + 1))
done
git -C "$CLIENT" rev-parse HEAD >"$CASES/../ORIGINAL_COMMIT" 2>/dev/null || echo unknown >"$CASES/../ORIGINAL_COMMIT"
echo "library differential: $count golden transcripts regenerated from $(cat "$CASES/../ORIGINAL_COMMIT")"
