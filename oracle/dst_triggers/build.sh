#!/bin/sh
# Daylight-saving differential check (item 172): runs the original client's
# time trigger, as-run and rundown version rules over the random (seeded)
# cases in cases.txt, once per zone with TZ=<zone>, and writes the golden file
# crates/caspar-ops/tests/dst_differential.rs replays.
#
#   oracle/dst_triggers/build.sh /path/to/casparcg-client
#
# Needs Qt 6 (apt install qt6-base-dev) and tzdata. New cases:
# python3 oracle/dst_triggers/gen_cases.py, then this.
set -e
SRC=${1:?path to casparcg-client}/src
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${TMPDIR:-/tmp}/caspar-dst-triggers-oracle
mkdir -p "$OUT"
QT_INC=$(pkg-config --variable=includedir Qt6Core)
g++ -std=c++17 -O1 -fPIC -w -I"$SRC/Common" $(pkg-config --cflags Qt6Core) -I"$QT_INC" \
    "$HERE/dst_triggers_oracle.cpp" -o "$OUT/dst_triggers_oracle" $(pkg-config --libs Qt6Core)
GOLDEN="$HERE/../../crates/caspar-ops/tests/golden/dst_triggers"
mkdir -p "$GOLDEN"
# cases.txt is not committed (.gitignore); the cases the golden file was
# made from are, gzipped beside it, so a run without new cases checks those.
if [ ! -f "$HERE/cases.txt" ]; then
    gzip -dc "$GOLDEN/cases.txt.gz" > "$HERE/cases.txt"
fi
ZONES=$(awk '{print $2}' "$HERE/cases.txt" | awk '!seen[$0]++')
: > "$OUT/all.txt"
for zone in $ZONES; do
    TZ=$zone LANG=C.UTF-8 LC_ALL= "$OUT/dst_triggers_oracle" "$zone" "$HERE/cases.txt" >> "$OUT/all.txt"
done
gzip -n -9 < "$OUT/all.txt" > "$GOLDEN/dst_triggers.txt.gz"
gzip -n -9 < "$HERE/cases.txt" > "$GOLDEN/cases.txt.gz"
git -C "$SRC/.." rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
pkg-config --modversion Qt6Core > "$GOLDEN/QT_VERSION"
echo "wrote crates/caspar-ops/tests/golden/dst_triggers ($(wc -l < "$OUT/all.txt") lines)"
