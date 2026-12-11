#!/usr/bin/env bash
# Build the scroll bar / tooltip / item-view / focus oracle and regenerate
# crates/caspar-ui/tests/golden/qt_chrome/<Theme>.golden and Qt's pictures.
#
#   oracle/qt_chrome/build.sh /path/to/casparcg-client [png dir]
#
# Needs qt6-base-dev; runs offscreen (Fusion, Qt 6.4 in CI).
set -euo pipefail

CLIENT="${1:?usage: build.sh /path/to/casparcg-client [png dir]}"
PNG="${2:-$(mktemp -d)}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-ui/tests/golden/qt_chrome"
mkdir -p "$OUT" "$GOLDEN" "$PNG"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/chrome_oracle" "$HERE/chrome_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

export QT_QPA_PLATFORM=offscreen
for theme in Curve Flat Light; do
    "$OUT/chrome_oracle" "$CLIENT/src" "$theme" "$PNG" > "$GOLDEN/$theme.golden" 2>/dev/null
done
pkg-config --modversion Qt6Widgets > "$GOLDEN/QT_VERSION"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || true
echo "goldens in $GOLDEN, Qt pictures in $PNG"
