#!/bin/sh
# Builds the batch-B oracle (media, audio and templates) against the original
# client's headers and Qt 6, then rewrites the golden file the Rust test
# replays. Run from anywhere; needs g++, pkg-config and qt6-base-dev.
#
#   CASPARCG_CLIENT=/path/to/casparcg-client oracle/common_media/build.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
golden="$root/crates/caspar-common/tests/golden"
# The original's commit the golden file was generated from. Set ORIGINAL_COMMIT
# (a commit, tag or branch) to move the pin; the file below records the result.
pin=${ORIGINAL_COMMIT:-$(cat "$golden/common_media.ORIGINAL_COMMIT")}
client=${CASPARCG_CLIENT:-"$root/target/oracle/casparcg-client"}
if [ ! -d "$client/src/Common" ]; then
    git clone --quiet https://github.com/inkvolcano/casparcg-client "$client"
fi
if [ -z "${CASPARCG_CLIENT:-}" ]; then
    # Our own clone: check out the pin. A checkout given in CASPARCG_CLIENT is
    # used as it is, and its commit is what gets recorded.
    git -C "$client" fetch --quiet origin
    git -C "$client" checkout --quiet --detach "$pin" 2>/dev/null ||
        git -C "$client" checkout --quiet --detach "origin/$pin"
fi
build="$root/target/oracle/common_media"
mkdir -p "$build" "$golden"
flags="-std=c++17 -fPIC -O1 $(pkg-config --cflags Qt6Core Qt6Gui)"
libs=$(pkg-config --libs Qt6Core Qt6Gui)

g++ $flags -I"$client/src" "$here/common_media_oracle.cpp" $libs -o "$build/common_media_oracle"
"$build/common_media_oracle" > "$root/crates/caspar-common/tests/golden/common_media.txt"
git -C "$client" rev-parse HEAD > "$golden/common_media.ORIGINAL_COMMIT"
echo "wrote crates/caspar-common/tests/golden/common_media.txt from $(cat "$golden/common_media.ORIGINAL_COMMIT")"
