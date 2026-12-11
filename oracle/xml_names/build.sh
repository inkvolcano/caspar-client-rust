#!/usr/bin/env bash
# Regenerate qtcompat's golden list of the characters QXmlStreamReader takes
# in a name (QXmlUtils::isNCName), by asking the real reader about every
# UTF-16 unit. Needs no client checkout.
#
#   oracle/xml_names/build.sh [/path/to/casparcg-client]
#
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev) and python3.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
g++ -std=c++17 -fPIC -O1 -w -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/xml_names" "$HERE/xml_names.cpp" -lQt6Core
"$OUT/xml_names" > "$OUT/chars.txt"
python3 "$HERE/ranges.py" "$OUT/chars.txt" "$ROOT/crates/qtcompat/tests/golden/xml_name_chars.txt"
echo "golden file written to crates/qtcompat/tests/golden/xml_name_chars.txt"
