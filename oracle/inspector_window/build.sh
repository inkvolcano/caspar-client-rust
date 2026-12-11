#!/usr/bin/env bash
# The original's Inspector in its window, edited and saved, for every case in
# cases.txt.
#
#   oracle/inspector_window/build.sh /path/to/casparcg-client
#
# Copies the client's src/ into build/src, adds this oracle beside Shell/ and
# builds it with the client's own CMake (the widgets, core, ... libraries, the
# real InspectorWidget, RundownTreeWidget and InspectorUndo; nothing stubbed).
# Writes crates/caspar-ui/tests/golden/inspector_window.golden, and plays
# sequences.txt (gen_sequences.py, item 349) into
# crates/caspar-ui/tests/golden/inspector_sequences.golden.gz.
#
# Needs what the full client needs on Linux: qt6-base-dev qt6-base-dev-tools
# qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite
# libboost-dev libvlc-dev libvlccore-dev cmake ninja-build. The first build
# takes about ten minutes on four cores; later ones reuse build/.
set -euo pipefail

CLIENT="${1:?usage: oracle/inspector_window/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT/cmake"

rm -rf "$OUT/src"
cp -a "$CLIENT/src" "$OUT/src"
# The client's CMake reads ../README, ../LICENSE, ../resources and ../lib.
for f in README LICENSE CHANGES.html CHANGES.md MANUAL.html CHANGELOG resources lib tools; do
    rm -rf "${OUT:?}/$f"
    ln -s "$CLIENT/$f" "$OUT/$f"
done
mkdir -p "$OUT/src/InspectorWindowOracle"
cp "$HERE/CMakeLists.txt.in" "$OUT/src/InspectorWindowOracle/CMakeLists.txt"
cp "$HERE/inspector_window_oracle.cpp" "$HERE/inspector_sequence_oracle.cpp" "$HERE/inspector_timing_oracle.cpp" \
    "$OUT/src/InspectorWindowOracle/"
grep -q InspectorWindowOracle "$OUT/src/CMakeLists.txt" \
    || echo 'add_subdirectory(InspectorWindowOracle)' >> "$OUT/src/CMakeLists.txt"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1 || true)"
cmake -S "$OUT/src" -B "$OUT/cmake" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    ${VLCCORE:+-DLIBVLCCORE_LIBRARY="$VLCCORE"} > "$OUT/cmake.log"
cmake --build "$OUT/cmake" --target inspector_window_oracle inspector_sequence_oracle inspector_timing_oracle -j "$(nproc)" > "$OUT/build.log"

GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
mkdir -p "$GOLDEN"
# Item 278: every spin box of every item type, for oracle/number_fields.
SPIN_FIELDS=1 QT_QPA_PLATFORM=offscreen "$OUT/cmake/InspectorWindowOracle/inspector_window_oracle" \
    "$HERE/cases.txt" "$ROOT/crates/caspar-commands/tests/compat/rundowns/defaults.xml" \
    > "$ROOT/crates/caspar-ui/tests/golden/number_fields/inspector.txt" 2> "$OUT/spin.log"
status=0
QT_QPA_PLATFORM=offscreen "$OUT/cmake/InspectorWindowOracle/inspector_window_oracle" \
    "$HERE/cases.txt" "$ROOT/crates/caspar-commands/tests/compat/rundowns/defaults.xml" \
    > "$GOLDEN/inspector_window.golden" 2> "$OUT/run.log" || status=$?
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/inspector_window.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/inspector_window.ORIGINAL_COMMIT"
seq_status=0
QT_QPA_PLATFORM=offscreen "$OUT/cmake/InspectorWindowOracle/inspector_sequence_oracle" \
    "$HERE/sequences.txt" "$ROOT/crates/caspar-commands/tests/compat/rundowns/defaults.xml" \
    2> "$OUT/run-sequences.log" | gzip -n -9 > "$GOLDEN/inspector_sequences.golden.gz" || seq_status=$?
[ "$seq_status" = 0 ] || status=$seq_status
# Item 399: when each edit takes effect, a step at a time.
timing_status=0
QT_QPA_PLATFORM=offscreen "$OUT/cmake/InspectorWindowOracle/inspector_timing_oracle" \
    "$HERE/timing.txt" "$ROOT/crates/caspar-commands/tests/compat/rundowns/defaults.xml" \
    > "$GOLDEN/inspector_timing.golden" 2> "$OUT/run-timing.log" || timing_status=$?
[ "$timing_status" = 0 ] || status=$timing_status
echo "inspector_window.golden regenerated from $(cat "$GOLDEN/inspector_window.ORIGINAL_COMMIT")"
if [ "$status" != 0 ]; then
    echo "some cases could not be run in the original (see the error: lines)" >&2
    grep -n '^error:' "$GOLDEN/inspector_window.golden" >&2 || true
    grep -n '^error:' "$GOLDEN/inspector_timing.golden" >&2 || true
fi
exit "$status"
