#!/usr/bin/env bash
# Every click with every modifier on the original's own rundown (work item
# 394), recorded for crates/caspar-ui/tests/rundown_mouse.rs.
#
#   oracle/rundown_mouse/build.sh /path/to/casparcg-client
#
# Copies the client into build/client, adds rundown_mouse_oracle beside
# Shell/ and builds it with the client's own CMake (as oracle/clone_factory
# does: the real RundownTreeWidget and item widgets), regenerates cases.txt
# (gen_cases.py) and runs them on rundown.xml (QT_QPA_PLATFORM=offscreen;
# the mouse goes through QWindowSystemInterface, Qt's own input path). Writes
# crates/caspar-ui/tests/golden/rundown_mouse.golden and its
# ORIGINAL_COMMIT.
#
# Needs what oracle/clone_factory needs (the full client's build
# dependencies, the client's submodules); the first build takes about ten
# minutes on four cores, later ones reuse build/.
set -euo pipefail

CLIENT="${1:?usage: oracle/rundown_mouse/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${BUILD:-$HERE/build}"
mkdir -p "$OUT/cmake" "$OUT/client"

(cd "$CLIENT" && tar --exclude=.git -cf - .) | tar -xf - -C "$OUT/client"
mkdir -p "$OUT/client/src/RundownMouseOracle"
cp "$HERE/CMakeLists.txt.in" "$OUT/client/src/RundownMouseOracle/CMakeLists.txt"
cp "$HERE/rundown_mouse_oracle.cpp" "$OUT/client/src/RundownMouseOracle/"
grep -q RundownMouseOracle "$OUT/client/src/CMakeLists.txt" \
    || echo 'add_subdirectory(RundownMouseOracle)' >> "$OUT/client/src/CMakeLists.txt"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1 || true)"
cmake -S "$OUT/client/src" -B "$OUT/cmake" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$OUT/cmake.log"
cmake --build "$OUT/cmake" --target rundown_mouse_oracle -j "$(nproc)" > "$OUT/build.log"
ORACLE="$OUT/cmake/RundownMouseOracle/rundown_mouse_oracle"

python3 "$HERE/gen_cases.py" > "$HERE/cases.txt"
GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
QT_QPA_PLATFORM=offscreen "$ORACLE" "$HERE/rundown.xml" "$HERE/cases.txt" \
    > "$GOLDEN/rundown_mouse.golden" 2> "$OUT/run.log"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/rundown_mouse.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/rundown_mouse.ORIGINAL_COMMIT"
echo "rundown_mouse golden regenerated from $(cat "$GOLDEN/rundown_mouse.ORIGINAL_COMMIT")"
