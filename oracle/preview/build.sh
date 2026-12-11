#!/usr/bin/env bash
# Build this crate's oracle from a checkout of the original C++ client and
# regenerate the golden file the Rust tests compare against.
#
#   oracle/preview/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/preview/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/../build"
GOLDEN="$HERE/../../crates/caspar-preview/tests/golden"
mkdir -p "$OUT" "$GOLDEN"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

g++ -std=c++17 -fPIC -O1 -w \
    -I"$SRC/Common" -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" \
    -o "$OUT/preview_oracle" "$HERE/preview_oracle.cpp" \
    $(pkg-config --libs Qt6Core Qt6Gui)

QT_QPA_PLATFORM=offscreen "$OUT/preview_oracle" > "$GOLDEN/preview.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
echo "wrote $(wc -l < "$GOLDEN/preview.golden") cases to crates/caspar-preview/tests/golden/preview.golden"

# The random differential cases (item 179) against the same checkout.
"$HERE/differential.sh" "$CLIENT"
