#!/usr/bin/env bash
# Build the sheets oracle from a checkout of the original C++ client and
# regenerate crates/caspar-sheets/tests/golden/*.golden, and random/*.golden.gz
# from the seeded random cases (python3 oracle/sheets/gen_cases.py writes those).
#
#   oracle/sheets/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers and moc (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/sheets/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O1 -w
       -DWIDGETS_LIBRARY -DCORE_LIBRARY -DCOMMON_LIBRARY
       -I"$SRC" -I"$SRC/Widgets" -I"$SRC/Core" -I"$SRC/Core/Models" -I"$SRC/Common"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtNetwork" -I"$QTINC/QtSql" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets")

MOCS=()
for header in SheetDataResolver SheetsProjectRegistry SheetCacheServer RelayClient LiveRunSheet; do
    "$MOC" -I"$SRC" -I"$SRC/Widgets" -I"$SRC/Common" "$SRC/Widgets/$header.h" -o "$OUT/moc_$header.cpp"
    MOCS+=("$OUT/moc_$header.cpp")
done

g++ "${FLAGS[@]}" -o "$OUT/sheets_oracle" \
    "$HERE/sheets_oracle.cpp" "$HERE/stubs.cpp" \
    "$SRC/Widgets/SheetDataResolver.cpp" "$SRC/Widgets/SheetsProjectRegistry.cpp" \
    "$SRC/Widgets/SheetCacheServer.cpp" "$SRC/Widgets/RelayClient.cpp" "$SRC/Widgets/TemplateInstaller.cpp" \
    "$SRC/Core/Models/ConfigurationModel.cpp" "$SRC/Core/Models/DeviceModel.cpp" "$SRC/Common/Xml.cpp" \
    "${MOCS[@]}" \
    -lQt6Core -lQt6Network

GOLDEN="$ROOT/crates/caspar-sheets/tests/golden"
for mode in json variant rows connection registry strain relay server panel; do
    "$OUT/sheets_oracle" "$mode" "$GOLDEN/$mode.cases" > "$GOLDEN/$mode.golden"
done

# The random cases (item 176): oracle/sheets/gen_cases.py writes them, gzipped.
for cases in "$GOLDEN"/random/*.cases.gz; do
    mode="$(basename "$cases" .cases.gz)"
    gunzip -c "$cases" > "$OUT/random-$mode.cases"
    "$OUT/sheets_oracle" "$mode" "$OUT/random-$mode.cases" | gzip -n -9 > "$GOLDEN/random/$mode.golden.gz"
done

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "sheets golden files regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
