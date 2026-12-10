#!/bin/sh
# Runs the original client's local-time rules (time triggers, as-run, version
# and backup names, run sheet and log stamps, the clock's GMT offset) in each
# zone of cases.txt and under several locales, and writes the golden file
# crates/caspar-ui/tests/locale_time.rs replays.
#
#   oracle/locale_time/build.sh /path/to/casparcg-client
#
# Needs Qt 6 (apt install qt6-base-dev) and tzdata. Every locale must print the
# same bytes: the original never formats a date or number through the system
# locale, and this proves it.
set -e
SRC=${1:?path to casparcg-client}/src
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${TMPDIR:-/tmp}/caspar-locale-time-oracle
mkdir -p "$OUT"
QT_INC=$(pkg-config --variable=includedir Qt6Core)
g++ -std=c++17 -fPIC -w -I"$SRC/Common" $(pkg-config --cflags Qt6Core) -I"$QT_INC" \
    "$HERE/locale_time_oracle.cpp" -o "$OUT/locale_time_oracle" $(pkg-config --libs Qt6Core)
GOLDEN="$HERE/../../crates/caspar-ui/tests/golden/locale_time"
mkdir -p "$GOLDEN"
ZONES=$(awk '{print $2}' "$HERE/cases.txt" | awk '!seen[$0]++')
: > "$OUT/all.txt"
for zone in $ZONES; do
    TZ=$zone LANG=C.UTF-8 LC_ALL= "$OUT/locale_time_oracle" "$zone" "$HERE/cases.txt" > "$OUT/c.txt"
    for lang in de_DE.UTF-8 fr_FR.UTF-8 ar_EG.UTF-8 fa_IR.UTF-8 hi_IN.UTF-8 th_TH.UTF-8 ja_JP.UTF-8; do
        TZ=$zone LANG=$lang LC_ALL= "$OUT/locale_time_oracle" "$zone" "$HERE/cases.txt" > "$OUT/l.txt"
        if ! cmp -s "$OUT/c.txt" "$OUT/l.txt"; then
            echo "$zone: output under $lang differs from C" >&2
            diff "$OUT/c.txt" "$OUT/l.txt" | head >&2
            exit 1
        fi
    done
    cat "$OUT/c.txt" >> "$OUT/all.txt"
done
gzip -n -9 < "$OUT/all.txt" > "$GOLDEN/locale_time.txt.gz"
git -C "$SRC/.." rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
pkg-config --modversion Qt6Core > "$GOLDEN/QT_VERSION"
echo "wrote crates/caspar-ui/tests/golden/locale_time/locale_time.txt.gz ($(wc -l < "$OUT/all.txt") lines)"
