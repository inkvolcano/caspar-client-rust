#!/usr/bin/env bash
# Build the Library panel's oracle against Qt 6 and regenerate its golden file.
#
#   oracle/library/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/library/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

g++ -std=c++17 -fPIC -O1 -w \
    -I"$SRC/Common" -I"$SRC" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/library_oracle" "$HERE/library_oracle.cpp" -lQt6Core

GOLDEN="$ROOT/crates/caspar-panel-library/tests/golden"
"$OUT/library_oracle" "$GOLDEN/library.cases" > "$GOLDEN/library.golden"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "library golden file regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
