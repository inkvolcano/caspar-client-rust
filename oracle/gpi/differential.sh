#!/bin/sh
# Differential oracle for crates/caspar-gpi (item 180): compiles the original
# gpio-client.cpp with oracle/gpi/differential_oracle.cpp, runs it on the
# random cases crates/caspar-gpi/tests/differential.rs wrote and regenerates
# crates/caspar-gpi/tests/data/differential.golden.
# Needs g++ and boost (apt install libboost-dev libboost-thread-dev libboost-chrono-dev).
# Takes about half a minute: the cases wait out the original's keep-alive timers.
#
#   oracle/gpi/differential.sh /path/to/casparcg-client
set -e
src="${1:?path to a casparcg-client checkout}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$here/../build/gpi"
data="$root/crates/caspar-gpi/tests/data"
mkdir -p "$out"
g++ -std=c++17 -O1 -I"$src/src/Gpi" "$here/differential_oracle.cpp" "$src/src/Gpi/gpio-client.cpp" \
    -o "$out/differential_oracle" -lboost_thread -lboost_chrono -lpthread -lutil
"$out/differential_oracle" "$data/differential.cases" > "$data/differential.golden"
git -C "$src" rev-parse HEAD > "$data/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$data/ORIGINAL_COMMIT"
echo "caspar-gpi differential golden regenerated"
