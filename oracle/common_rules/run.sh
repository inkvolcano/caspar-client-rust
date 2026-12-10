#!/bin/sh
# Builds the batch-A oracle against the original client's headers and Qt 6,
# then rewrites the golden file the Rust tests replay. Also regenerates the
# QChar tables. Run from anywhere; needs g++, pkg-config and qt6-base-dev.
#
#   CASPARCG_CLIENT=/path/to/casparcg-client oracle/common_rules/run.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
client=${CASPARCG_CLIENT:-"$root/target/oracle/casparcg-client"}
if [ ! -d "$client/src/Common" ]; then
    git clone --depth 1 https://github.com/inkvolcano/casparcg-client "$client"
fi
build="$root/target/oracle/common_rules"
mkdir -p "$build" "$root/crates/caspar-common/tests/golden"
flags="-std=c++17 -fPIC -O1 $(pkg-config --cflags Qt6Core)"
libs=$(pkg-config --libs Qt6Core)

g++ $flags "$here/qchar_tables.cpp" $libs -o "$build/qchar_tables"
"$build/qchar_tables" > "$root/crates/caspar-common/src/qt/tables.rs"

g++ $flags -I"$client/src" "$here/rules_oracle.cpp" $libs -o "$build/rules_oracle"
# Local time is UTC, so no daylight-saving change moves a wall-clock time.
TZ=UTC "$build/rules_oracle" "$here/cases.txt" > "$root/crates/caspar-common/tests/golden/common_rules.txt"
echo "wrote crates/caspar-common/tests/golden/common_rules.txt"
