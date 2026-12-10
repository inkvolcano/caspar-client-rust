#!/usr/bin/env bash
# Build the settings oracle and regenerate caspar-settings' golden files.
#
#   oracle/settings/build.sh /path/to/casparcg-client
#
# Needs Qt 6 Core headers (Debian/Ubuntu: qt6-base-dev). Drives Qt's own
# QSettings (INI format) and QJsonDocument, and the original client's
# header-only Common/LayoutPreset.h.
set -euo pipefail

CLIENT="${1:?usage: oracle/settings/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/settings_oracle" "$HERE/settings_oracle.cpp" -lQt6Core

GOLDEN="$ROOT/crates/caspar-settings/tests/golden"
rm -f "$GOLDEN"/ini-write/*.ini
"$OUT/settings_oracle" ini-write "$GOLDEN/ini-write"
for input in "$GOLDEN"/ini-read/*.ini; do
    "$OUT/settings_oracle" ini-read "$input" > "${input%.ini}.dump" 2>/dev/null
    "$OUT/settings_oracle" push-load "$input" > "${input%.ini}.push"
done
"$OUT/settings_oracle" layout > "$GOLDEN/layout.golden"
(cd "$CLIENT" && git rev-parse HEAD) > "$GOLDEN/ORIGINAL_COMMIT"
qmake6 -query QT_VERSION > "$GOLDEN/QT_VERSION" 2>/dev/null || true
echo "golden files written to $GOLDEN"
