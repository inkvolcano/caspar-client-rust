#!/bin/sh
# Builds the status-panels oracle against the original client and Qt 6, and
# rewrites crates/caspar-panel-status/tests/golden/status_panels.txt.
#
#   oracle/status_panels/build.sh /path/to/casparcg-client
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
client=${1:-${CASPARCG_CLIENT:-"$root/target/oracle/casparcg-client"}}
if [ ! -d "$client/src/Common" ]; then
    git clone --depth 1 https://github.com/inkvolcano/casparcg-client "$client"
fi
build="$root/target/oracle/status_panels"
golden="$root/crates/caspar-panel-status/tests/golden"
mkdir -p "$build" "$golden"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) -I"$client/src" -I"$client/src/Common" \
    "$here/status_panels_oracle.cpp" "$client/src/Common/Timecode.cpp" \
    $(pkg-config --libs Qt6Core) -o "$build/status_panels_oracle"
TZ=UTC "$build/status_panels_oracle" > "$golden/status_panels.txt"
git -C "$client" rev-parse HEAD > "$golden/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$golden/ORIGINAL_COMMIT"
echo "wrote crates/caspar-panel-status/tests/golden/status_panels.txt"
