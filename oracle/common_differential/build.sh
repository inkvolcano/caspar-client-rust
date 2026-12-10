#!/bin/sh
# caspar-common differential check (item 168): runs the original client's
# src/Common rules over the random (seeded) cases gen_cases.py writes, and
# stores the answers crates/caspar-common/tests/differential.rs replays.
#
#   oracle/common_differential/build.sh /path/to/casparcg-client
#
# Batch A cases go through oracle/common_rules/rules_oracle.cpp (the same
# program as the fixed golden file); batch B and C cases through
# differential.cpp. Needs g++, pkg-config and qt6-base-dev. Without
# rules_cases.txt / cases.jsonl beside this script (a fresh checkout), the
# committed cases are used; `python3 gen_cases.py` makes new ones.
set -eu
client=${1:?usage: oracle/common_differential/build.sh /path/to/casparcg-client}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/common_differential"
golden="$root/crates/caspar-common/tests/golden/differential"
mkdir -p "$build" "$golden"

[ -f "$here/rules_cases.txt" ] || gzip -dc "$golden/rules_cases.txt.gz" > "$here/rules_cases.txt"
[ -f "$here/cases.jsonl" ] || gzip -dc "$golden/cases.jsonl.gz" > "$here/cases.jsonl"

g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) -I"$client/src" \
    "$root/oracle/common_rules/rules_oracle.cpp" $(pkg-config --libs Qt6Core) -o "$build/rules_oracle"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Gui) -I"$client/src" -I"$client/src/Common" -DCOMMON_EXPORT= \
    "$here/differential.cpp" $(pkg-config --libs Qt6Gui) -o "$build/differential"

# Local time is UTC, so no daylight-saving change moves a wall-clock time.
TZ=UTC "$build/rules_oracle" "$here/rules_cases.txt" > "$build/rules.txt"
TZ=UTC "$build/differential" "$here/cases.jsonl" "$build/answers.jsonl"

gzip -n -9 < "$build/rules.txt" > "$golden/rules.txt.gz"
gzip -n -9 < "$build/answers.jsonl" > "$golden/answers.jsonl.gz"
gzip -n -9 < "$here/rules_cases.txt" > "$golden/rules_cases.txt.gz"
gzip -n -9 < "$here/cases.jsonl" > "$golden/cases.jsonl.gz"
git -C "$client" rev-parse HEAD > "$golden/ORIGINAL_COMMIT"
pkg-config --modversion Qt6Core > "$golden/QT_VERSION"
echo "wrote crates/caspar-common/tests/golden/differential ($(grep -vc '^#' "$build/rules.txt") batch A, $(wc -l < "$build/answers.jsonl") batch B/C answers)"
