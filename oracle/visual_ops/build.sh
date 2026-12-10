#!/usr/bin/env bash
# Item 187: builds the full C++ client with the visual capture hook
# (VisualCapture.cpp + two calls in Main.cpp, see patch_client.py) for
# tests/visual/ops/run.sh. The checkout is changed in place, so use a scratch
# clone:
#
#   git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client /tmp/cpp
#   oracle/visual_ops/build.sh /tmp/cpp            # builds /tmp/cpp/build (~10 min)
#   tests/visual/ops/run.sh /tmp/cpp/build
#
# Needs (Debian/Ubuntu): qt6-base-dev qt6-5compat-dev qt6-base-dev-tools
# qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite libvlc-dev
# libvlccore-dev libboost-dev libboost-thread-dev libboost-chrono-dev cmake,
# and to run: xvfb imagemagick gstreamer1.0-plugins-base gstreamer1.0-plugins-good.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
client=$(cd "$1" && pwd)
build=${2:-$client/build}
python3 "$here/patch_client.py" "$client"
mkdir -p "$build"
cd "$build"
vlccore=$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1)
cmake "$client/src" -DCMAKE_BUILD_TYPE=Release ${vlccore:+-DLIBVLCCORE_LIBRARY=$vlccore} >/dev/null
make -j"$(nproc)" shell
echo "built $build/Shell/casparcg-client"
