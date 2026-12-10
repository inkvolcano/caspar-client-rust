#!/usr/bin/env bash
# Regenerate caspar-updater's golden files from a checkout of the original.
#
#   oracle/caspar-updater/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev) and python3.
set -euo pipefail

CLIENT="${1:?usage: oracle/caspar-updater/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-updater/tests/golden"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

g++ -std=c++17 -fPIC -O1 -w -DWIDGETS_LIBRARY \
    -I"$SRC/Common" -I"$SRC/Widgets" -I"$SRC" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/updater_oracle" \
    "$HERE/updater_oracle.cpp" "$SRC/Widgets/ServerProcessControl.cpp" \
    -lQt6Core

# Nightly listings are read as local time; the golden files are UTC.
TZ=UTC "$OUT/updater_oracle" "$GOLDEN/updater_cases.txt" "$GOLDEN/updater_cases.golden"
python3 "$HERE/updater_scripts.py" "$CLIENT" "$GOLDEN"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden files written to $GOLDEN"
