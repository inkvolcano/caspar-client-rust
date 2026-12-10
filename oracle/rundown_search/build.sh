#!/usr/bin/env bash
# Build the rundown search bar oracle from a checkout of the original C++
# client and regenerate crates/caspar-ui/tests/golden/rundown_search.golden.
#
#   oracle/rundown_search/build.sh /path/to/casparcg-client
#
# Needs Qt 6 widgets and test development files (Debian/Ubuntu: qt6-base-dev).
# Runs on the offscreen platform, so no display is needed.
set -euo pipefail

CLIENT="${1:?usage: oracle/rundown_search/build.sh /path/to/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

python3 -I "$HERE/extract.py" "$CLIENT/src/Widgets/Rundown/RundownWidget.cpp" > "$OUT/search_extract.inc"
g++ -std=c++17 -fPIC -O1 -w -I"$OUT" \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/search_oracle" "$HERE/search_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
QT_QPA_PLATFORM=offscreen "$OUT/search_oracle" < "$GOLDEN/rundown_search.cases" > "$GOLDEN/rundown_search.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/rundown_search.ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/rundown_search.ORIGINAL_COMMIT"
echo "rundown_search.golden regenerated from $(cat "$GOLDEN/rundown_search.ORIGINAL_COMMIT")"
