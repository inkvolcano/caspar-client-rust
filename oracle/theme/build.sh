#!/usr/bin/env bash
# Build the theme oracle from a checkout of the original C++ client and
# regenerate crates/caspar-ui/tests/golden/theme/.
#
#   oracle/theme/build.sh /path/to/casparcg-client
#
# Needs Qt 6 Widgets development headers (Debian/Ubuntu: qt6-base-dev).
# Rendering runs on Qt's offscreen platform, so no display is needed.
set -euo pipefail

CLIENT="${1:?usage: oracle/theme/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-ui/tests/golden/theme"
mkdir -p "$OUT" "$GOLDEN"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" \
    -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets" \
    -o "$OUT/theme_oracle" "$HERE/theme_oracle.cpp" \
    -lQt6Widgets -lQt6Gui -lQt6Core

export QT_QPA_PLATFORM=offscreen
"$OUT/theme_oracle" hsl > "$GOLDEN/hsl.golden"
"$OUT/theme_oracle" channels > "$GOLDEN/channels.golden"
"$OUT/theme_oracle" semantic > "$GOLDEN/semantic.golden"
for theme in Curve Flat Light; do
    "$OUT/theme_oracle" paint "$SRC" "$theme" "$GOLDEN/$theme.png" > "$GOLDEN/$theme.golden"
done
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
