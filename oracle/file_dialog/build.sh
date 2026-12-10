#!/usr/bin/env bash
# Build the QFileDialog oracle (work item 390) and dump the widget file
# dialog the C++ client shows where Qt has no native one.
#
#   oracle/file_dialog/build.sh <casparcg-client checkout> [out-dir]
#
# Run it inside a desktop from tests/visual/desktops/desktop.sh kde (source
# its env) so Qt reads the same kdeglobals; facts go to
# <out-dir>/<theme>-<mode>/facts.txt. Needs qt6-base-dev.
set -euo pipefail
CLIENT="$(realpath "${1:?usage: build.sh <casparcg-client checkout> [out-dir]}")"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${2:-$ROOT/target/oracle/file_dialog}"
mkdir -p "$HERE/build" "$OUT"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Widgets) \
    -o "$HERE/build/file_dialog_oracle" "$HERE/file_dialog_oracle.cpp" $(pkg-config --libs Qt6Widgets)

# A fixed folder: a sub-folder, the rundown, and files the filter hides.
FIXTURE="$OUT/fixture"
rm -rf "$FIXTURE"
mkdir -p "$FIXTURE/Shows" "$FIXTURE/archive"
head -c 8612 /dev/zero > "$FIXTURE/smoke.xml"
printf 'x' > "$FIXTURE/notes.txt"
printf '<a/>' > "$FIXTURE/Big Show.XML"
touch -d '2026-12-10 16:35:00' "$FIXTURE"/* "$FIXTURE/Shows" "$FIXTURE/archive"

for theme in Flat Curve Light; do
    for mode in open save folder; do
        dir="$OUT/$theme-$mode"
        name="-"
        [[ $mode == save ]] && name="Untitled.xml"
        "$HERE/build/file_dialog_oracle" "$CLIENT/src" "$theme" "$mode" "$FIXTURE" "$dir" "$name" 12 > "$dir.txt" 2> "$dir.log" || true
        mv "$dir.txt" "$dir/facts.txt" 2> /dev/null || true
    done
done
echo "facts in $OUT/*/facts.txt"
