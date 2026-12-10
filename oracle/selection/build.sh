#!/usr/bin/env bash
# Selection and current row after every rundown operation, in the
# original's own rundown (work item 425).
#
#   oracle/selection/build.sh /path/to/casparcg-client [cases] [seed]
#
# Copies the client into build/client (BUILD= another directory, to reuse a
# client build), adds selection_oracle beside Shell/ and builds it with the
# client's own CMake. gen_cases.py writes the cases: the hand-written ones in
# cases.txt, then [cases] random ones (default 400) from [seed] (default
# 425). The oracle runs them on the real RundownTreeWidget and writes
# crates/caspar-ui/tests/golden/selection.golden.gz for
# crates/caspar-ui/tests/selection_differential.rs. With other arguments the
# committed file is left alone and the transcript is build/selection.golden:
#
#   oracle/selection/build.sh <client> 3000 7
#   SELECTION_GOLDEN=$PWD/oracle/selection/build/selection.golden \
#     cargo test -p caspar-ui --test selection_differential
#
# Needs what the full client needs on Linux (see oracle/clone_factory) plus
# Qt6 Test. The first build takes about ten minutes on four cores.
set -euo pipefail

CLIENT="${1:?usage: oracle/selection/build.sh /path/to/casparcg-client [cases] [seed]}"
CASES="${2:-400}"
SEED="${3:-425}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${BUILD:-$HERE/build}"
mkdir -p "$OUT/cmake" "$OUT/client"

(cd "$CLIENT" && tar --exclude=.git -cf - .) | tar -xf - -C "$OUT/client"
mkdir -p "$OUT/client/src/SelectionOracle"
cp "$HERE/CMakeLists.txt.in" "$OUT/client/src/SelectionOracle/CMakeLists.txt"
cp "$HERE/selection_oracle.cpp" "$OUT/client/src/SelectionOracle/"
grep -q SelectionOracle "$OUT/client/src/CMakeLists.txt" \
    || echo 'add_subdirectory(SelectionOracle)' >> "$OUT/client/src/CMakeLists.txt"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1 || true)"
cmake -S "$OUT/client/src" -B "$OUT/cmake" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$OUT/cmake.log"
cmake --build "$OUT/cmake" --target selection_oracle -j "$(nproc)" > "$OUT/build.log"
ORACLE="$OUT/cmake/SelectionOracle/selection_oracle"

python3 "$HERE/gen_cases.py" "$HERE/cases.txt" "$CASES" "$SEED" > "$OUT/selection.cases"
QT_QPA_PLATFORM=offscreen "$ORACLE" "$OUT/selection.cases" > "$OUT/selection.golden" 2> "$OUT/run.log"

if [ "$CASES" != 400 ] || [ "$SEED" != 425 ]; then
    echo "$CASES random cases from seed $SEED: $OUT/selection.golden (committed golden left alone)"
    exit 0
fi
GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
gzip -9n < "$OUT/selection.golden" > "$GOLDEN/selection.golden.gz"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/selection.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/selection.ORIGINAL_COMMIT"
echo "selection golden regenerated from $(cat "$GOLDEN/selection.ORIGINAL_COMMIT")"
