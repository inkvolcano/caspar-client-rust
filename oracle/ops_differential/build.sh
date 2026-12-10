#!/bin/sh
# caspar-ops differential check (item 175): runs the original client's
# find/replace, readiness, rundown version, shotbox, time trigger, as-run,
# watch folder and template installer rules over the random (seeded) cases in
# cases.jsonl, with TZ=UTC, and writes the golden file
# crates/caspar-ops/tests/differential.rs replays.
#
#   oracle/ops_differential/build.sh /path/to/casparcg-client
#
# Needs Qt 6 (apt install qt6-base-dev) and g++. New cases:
# python3 oracle/ops_differential/gen_cases.py, then this. Without a
# cases.jsonl (a fresh checkout, the nightly run) the committed cases are used.
set -e
SRC=${1:?path to casparcg-client}/src
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${TMPDIR:-/tmp}/caspar-ops-differential-oracle
mkdir -p "$OUT"
QT_INC=$(pkg-config --variable=includedir Qt6Core)
g++ -std=c++17 -O1 -fPIC -w -DWIDGETS_LIBRARY -DCORE_LIBRARY \
    -I"$SRC" -I"$SRC/Widgets" -I"$SRC/Core" -I"$SRC/Common" -I"$SRC/Core/Models" \
    $(pkg-config --cflags Qt6Core) -I"$QT_INC" -I"$QT_INC/QtSql" -I"$QT_INC/QtGui" -I"$QT_INC/QtWidgets" \
    "$HERE/ops_differential_oracle.cpp" "$SRC/../tools/test-paths-stubs.cpp" "$SRC/Widgets/TemplateInstaller.cpp" \
    "$SRC/Core/Models/ConfigurationModel.cpp" "$SRC/Core/Models/DeviceModel.cpp" \
    -o "$OUT/ops_differential_oracle" $(pkg-config --libs Qt6Core)
GOLDEN="$HERE/../../crates/caspar-ops/tests/golden/differential"
mkdir -p "$GOLDEN"
[ -f "$HERE/cases.jsonl" ] || gzip -dc "$GOLDEN/cases.jsonl.gz" > "$HERE/cases.jsonl"
TZ=UTC LANG=C.UTF-8 LC_ALL= "$OUT/ops_differential_oracle" "$HERE/cases.jsonl" "$OUT" > "$OUT/answers.jsonl"
gzip -n -9 < "$OUT/answers.jsonl" > "$GOLDEN/answers.jsonl.gz"
gzip -n -9 < "$HERE/cases.jsonl" > "$GOLDEN/cases.jsonl.gz"
git -C "$SRC/.." rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
pkg-config --modversion Qt6Core > "$GOLDEN/QT_VERSION"
echo "wrote crates/caspar-ops/tests/golden/differential ($(wc -l < "$OUT/answers.jsonl") answers)"
