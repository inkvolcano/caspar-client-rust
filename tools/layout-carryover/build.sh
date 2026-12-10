#!/usr/bin/env bash
# Builds the C++ half (layout_carryover.cpp) inside a checkout of the
# original client, against its own libraries.
#
#   tools/layout-carryover/build.sh <casparcg-client checkout>
#
# Needs what the full client needs on Linux (docs/testing/linux.md), and the
# submodules (git submodule update --init). Prints the binary's path.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
client=$(cd "${1:?casparcg-client checkout}" && pwd)
mkdir -p "$client/src/LayoutCarryover"
cp "$here/layout_carryover.cpp" "$here/CMakeLists.txt" "$client/src/LayoutCarryover/"
grep -q "add_subdirectory(LayoutCarryover)" "$client/src/CMakeLists.txt" ||
    echo "add_subdirectory(LayoutCarryover)" >>"$client/src/CMakeLists.txt"
mkdir -p "$client/build"
cd "$client/build"
cmake ../src -DCMAKE_BUILD_TYPE=Release \
    -DLIBVLCCORE_LIBRARY="$(ls /usr/lib/*/libvlccore.so.* | head -1)" >/dev/null
make -j"$(nproc)" layout_carryover >&2
find "$client/build" -name layout_carryover -type f -perm -u+x | head -1
