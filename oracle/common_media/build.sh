#!/bin/sh
# Builds the batch-B oracle (media, audio and templates) against the original
# client's headers and Qt 6, then rewrites the golden file the Rust test
# replays. Run from anywhere; needs g++, pkg-config and qt6-base-dev.
#
#   CASPARCG_CLIENT=/path/to/casparcg-client oracle/common_media/build.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
client=${CASPARCG_CLIENT:-"$root/target/oracle/casparcg-client"}
if [ ! -d "$client/src/Common" ]; then
    git clone --depth 1 https://github.com/inkvolcano/casparcg-client "$client"
fi
build="$root/target/oracle/common_media"
mkdir -p "$build" "$root/crates/caspar-common/tests/golden"
flags="-std=c++17 -fPIC -O1 $(pkg-config --cflags Qt6Core Qt6Gui)"
libs=$(pkg-config --libs Qt6Core Qt6Gui)

g++ $flags -I"$client/src" "$here/common_media_oracle.cpp" $libs -o "$build/common_media_oracle"
"$build/common_media_oracle" > "$root/crates/caspar-common/tests/golden/common_media.txt"
echo "wrote crates/caspar-common/tests/golden/common_media.txt"
