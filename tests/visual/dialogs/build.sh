#!/usr/bin/env bash
# Builds the C++ half (capture.cpp) inside a checkout of the original client.
#
#   tests/visual/dialogs/build.sh <casparcg-client checkout>
#
# Needs what tests/visual/settings/build.sh needs. Reuses <checkout>/build
# when the client was built there. Prints the binary's path.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
client=$(cd "${1:?casparcg-client checkout}" && pwd)
mkdir -p "$client/src/VisualDialogs"
cp "$here/capture.cpp" "$here/CMakeLists.txt" "$client/src/VisualDialogs/"
cp "$here/../../../tools/visual/geometry/dialogs/qt_geometry.h" "$client/src/VisualDialogs/"
grep -q "add_subdirectory(VisualDialogs)" "$client/src/CMakeLists.txt" ||
    echo "add_subdirectory(VisualDialogs)" >>"$client/src/CMakeLists.txt"
mkdir -p "$client/build"
cd "$client/build"
generator=()
[[ -f build.ninja ]] && generator=(-G Ninja)
cmake ../src "${generator[@]}" -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DLIBVLCCORE_LIBRARY="$(ls /usr/lib/*/libvlccore.so.* | head -1)" >/dev/null
cmake --build . --target visual_dialogs -j"$(nproc)" >&2
find "$client/build" -name visual_dialogs -type f -perm -u+x | head -1
