#!/bin/sh
# Builds the batch-A oracle against the original client's headers and Qt 6,
# then rewrites the golden file the Rust tests replay.
# (The QChar tables moved to oracle/qtcompat/build.sh.) Run from anywhere; needs g++, pkg-config and qt6-base-dev.
#
#   CASPARCG_CLIENT=/path/to/casparcg-client oracle/common_rules/run.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
golden="$root/crates/caspar-common/tests/golden"
# The original's commit the golden file was generated from. Set ORIGINAL_COMMIT
# (a commit, tag or branch) to move the pin; the file below records the result.
pin=${ORIGINAL_COMMIT:-$(cat "$golden/common_rules.ORIGINAL_COMMIT")}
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
build="$root/target/oracle/common_rules"
mkdir -p "$build" "$golden"
flags="-std=c++17 -fPIC -O1 $(pkg-config --cflags Qt6Core)"
libs=$(pkg-config --libs Qt6Core)

g++ $flags -I"$client/src" "$here/rules_oracle.cpp" $libs -o "$build/rules_oracle"
# Local time is UTC, so no daylight-saving change moves a wall-clock time.
TZ=UTC "$build/rules_oracle" "$here/cases.txt" > "$root/crates/caspar-common/tests/golden/common_rules.txt"
# The random run sheet, live run sheet and check-in cases (oracle/sheets/gen_cases.py, item 176).
TZ=UTC "$build/rules_oracle" "$here/sheets_random_cases.txt" > "$root/crates/caspar-common/tests/golden/common_rules_sheets_random.txt"
git -C "$client" rev-parse HEAD > "$golden/common_rules.ORIGINAL_COMMIT"
echo "wrote crates/caspar-common/tests/golden/common_rules.txt from $(cat "$golden/common_rules.ORIGINAL_COMMIT")"
