#!/usr/bin/env bash
# Linked clones and new rows, random, in the original's own rundowns.
#
#   oracle/clone_factory/build.sh /path/to/casparcg-client [cases] [seed]
#
# Copies the client into build/client, adds clone_factory_oracle beside
# Shell/ and builds it with the client's own CMake (the widgets, core, ...
# libraries; nothing stubbed). Then:
#
#   1. clone_factory_oracle --fields writes every factory type's new row,
#   2. gen_cases.py writes [cases] random cases (default 300) from [seed]
#      (default 206) using those rows for its random edits,
#   3. clone_factory_oracle runs them,
#
# and writes crates/caspar-rundown/tests/golden/clone_factory.golden.gz (the
# oracle's transcript, which holds the steps too) for
# crates/caspar-rundown/tests/clone_factory_differential.rs. A bigger run on
# another seed, without touching the committed file:
#
#   oracle/clone_factory/build.sh <client> 3000 7
#   CLONE_FACTORY_GOLDEN=$PWD/oracle/clone_factory/build/clone_factory.golden \
#     cargo test -p caspar-rundown --test clone_factory_differential
#
# (with arguments other than the defaults the committed file is left alone).
#
# Needs what the full client needs on Linux: qt6-base-dev qt6-base-dev-tools
# qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite
# libboost-all-dev libvlc-dev libvlccore-dev cmake ninja-build, and the
# client's submodules (git submodule update --init). The first build takes
# about ten minutes on four cores; later ones reuse build/.
set -euo pipefail

CLIENT="${1:?usage: oracle/clone_factory/build.sh /path/to/casparcg-client [cases] [seed]}"
CASES="${2:-300}"
SEED="${3:-206}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT/cmake"

# The whole checkout: src/ refers to ../lib and ../README.
mkdir -p "$OUT/client"
(cd "$CLIENT" && tar --exclude=.git -cf - .) | tar -xf - -C "$OUT/client"
mkdir -p "$OUT/client/src/CloneFactoryOracle"
cp "$HERE/CMakeLists.txt.in" "$OUT/client/src/CloneFactoryOracle/CMakeLists.txt"
cp "$HERE/clone_factory_oracle.cpp" "$OUT/client/src/CloneFactoryOracle/"
grep -q CloneFactoryOracle "$OUT/client/src/CMakeLists.txt" \
    || echo 'add_subdirectory(CloneFactoryOracle)' >> "$OUT/client/src/CMakeLists.txt"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1 || true)"
cmake -S "$OUT/client/src" -B "$OUT/cmake" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$OUT/cmake.log"
cmake --build "$OUT/cmake" --target clone_factory_oracle -j "$(nproc)" > "$OUT/build.log"
ORACLE="$OUT/cmake/CloneFactoryOracle/clone_factory_oracle"

GOLDEN="$ROOT/crates/caspar-rundown/tests/golden"
export QT_QPA_PLATFORM=offscreen
"$ORACLE" --fields "$ROOT/crates/caspar-commands/tests/golden/item_factory.types" > "$OUT/fields.txt"
python3 "$HERE/gen_cases.py" "$OUT/fields.txt" "$CASES" "$SEED" > "$OUT/clone_factory.cases"
"$ORACLE" "$OUT/clone_factory.cases" > "$OUT/clone_factory.golden" 2> "$OUT/run.log"

if [ "$CASES" != 300 ] || [ "$SEED" != 206 ]; then
    echo "$CASES cases from seed $SEED: $OUT/clone_factory.golden (committed golden left alone)"
    exit 0
fi
gzip -9n < "$OUT/clone_factory.golden" > "$GOLDEN/clone_factory.golden.gz"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/clone_factory.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/clone_factory.ORIGINAL_COMMIT"
echo "clone_factory golden regenerated from $(cat "$GOLDEN/clone_factory.ORIGINAL_COMMIT") ($CASES cases, seed $SEED)"
