#!/usr/bin/env bash
# Builds the original client's `shell` target, then the panel harness linked
# with the same objects and libraries (Main.cpp is #included by the harness
# with its main() renamed).
#
#   tests/visual/library/cpp/build-cpp.sh <casparcg-client> <build-dir>
#
# Needs what the full client needs on Linux (see docs/visual/README.md).
# Prints the harness path.
set -euo pipefail
CLIENT="$(cd "${1:?usage: build-cpp.sh <casparcg-client> <build-dir>}" && pwd)"
BUILD="${2:?usage: build-cpp.sh <casparcg-client> <build-dir>}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$BUILD"
BUILD="$(cd "$BUILD" && pwd)"

if [ ! -f "$BUILD/Makefile" ]; then
    vlccore=$(ls /usr/lib/*/libvlccore.so.* 2>/dev/null | head -1)
    cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release \
        ${vlccore:+-DLIBVLCCORE_LIBRARY=$vlccore} >"$BUILD/cmake.log"
fi
make -C "$BUILD" -j"$(nproc)" shell >"$BUILD/make.log"

dir="$BUILD/Shell/CMakeFiles/shell.dir"
flags() { sed -n "s/^$1 = //p" "$dir/flags.make"; }
out="$BUILD/visual_harness"
# shellcheck disable=SC2046
eval g++ $(flags CXX_DEFINES) $(flags CXX_INCLUDES) $(flags CXX_FLAGS) \
    -I"$CLIENT/src/Shell" -I"$CLIENT/src/Widgets" \
    -c "$HERE/harness.cpp" -o "$BUILD/visual_harness.o"
# The shell's own link line, with Main.cpp.o swapped for the harness.
link=$(cat "$dir/link.txt")
link=${link//CMakeFiles\/shell.dir\/Main.cpp.o/$BUILD/visual_harness.o}
link=$(sed -E 's/ -o [^ ]+/ -o __OUT__/' <<<"$link")
link=${link//__OUT__/$out}
(cd "$BUILD/Shell" && eval "$link")
echo "$out"
