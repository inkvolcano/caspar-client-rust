#!/usr/bin/env bash
# Builds the C++ half (capture.cpp) inside a checkout of the original client.
#
#   tests/visual/whats-new/build.sh <casparcg-client checkout>
#
# Needs what the full client needs on Linux (docs/testing/linux.md, and
# venue-acceptance: qt6-base-dev qt6-base-dev-tools qt6-5compat-dev
# qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite libvlc-dev
# libvlccore-dev libboost-dev libboost-thread-dev libboost-chrono-dev cmake),
# and the submodules (git submodule update --init). Prints the binary's path.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
client=$(cd "${1:?casparcg-client checkout}" && pwd)
mkdir -p "$client/src/VisualWhatsNew"
cp "$here/capture.cpp" "$here/CMakeLists.txt" "$client/src/VisualWhatsNew/"
grep -q "add_subdirectory(VisualWhatsNew)" "$client/src/CMakeLists.txt" ||
    echo "add_subdirectory(VisualWhatsNew)" >>"$client/src/CMakeLists.txt"
mkdir -p "$client/build"
cd "$client/build"
cmake ../src -DCMAKE_BUILD_TYPE=Release \
    -DLIBVLCCORE_LIBRARY="$(ls /usr/lib/*/libvlccore.so.* | head -1)" >/dev/null
make -j"$(nproc)" visual_whats_new >&2
find "$client/build" -name visual_whats_new -type f -perm -u+x | head -1
