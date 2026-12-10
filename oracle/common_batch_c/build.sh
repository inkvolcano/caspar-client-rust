#!/bin/sh
# Builds oracle.cpp against the original client's headers and Qt 6 and writes
# the golden file crates/caspar-common/tests/oracle_batch_c.rs replays.
#
#   oracle/common_batch_c/build.sh /path/to/casparcg-client
#
# Needs g++, pkg-config and qt6-base-dev.
set -eu
client=${1:?usage: oracle/common_batch_c/build.sh /path/to/casparcg-client}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/common_batch_c"
mkdir -p "$build" "$root/crates/caspar-common/tests/golden"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Gui) -I"$client/src" -I"$client/src/Common" -DCOMMON_EXPORT= \
    "$here/oracle.cpp" $(pkg-config --libs Qt6Gui) -o "$build/oracle"
"$build/oracle" "$build/batch_c.jsonl" 2>/dev/null
gzip -9 -n -c "$build/batch_c.jsonl" > "$root/crates/caspar-common/tests/golden/batch_c.jsonl.gz"
git -C "$client" rev-parse HEAD > "$root/crates/caspar-common/tests/golden/batch_c.ORIGINAL_COMMIT" 2>/dev/null || true
echo "wrote crates/caspar-common/tests/golden/batch_c.jsonl.gz"
