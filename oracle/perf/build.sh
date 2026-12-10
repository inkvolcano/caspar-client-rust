#!/usr/bin/env bash
# Time the original C++ client's code on the bench workloads, on this machine.
#
#   oracle/perf/build.sh /path/to/casparcg-client [out.txt]
#
# Needs what the amcp and db oracles need (qt6-base-dev qt6-5compat-dev
# libqt6sql6-sqlite). Built at
# -O2, as a CMake Release build of the client is.
set -euo pipefail

CLIENT="${1:?usage: oracle/perf/build.sh /path/to/casparcg-client [out.txt]}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
RESULT="${2:-$OUT/cpp.txt}"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O2 -DNDEBUG -w
       -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
       -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat" -I"$QTINC/QtGui")

"$MOC" "$SRC/Caspar/AmcpDevice.h" -o "$OUT/moc_AmcpDevice.cpp"
"$MOC" "$SRC/Caspar/CasparDevice.h" -o "$OUT/moc_CasparDevice.cpp"

g++ "${FLAGS[@]}" -o "$OUT/perf_oracle" \
    "$HERE/perf_oracle.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "$OUT/moc_AmcpDevice.cpp" "$OUT/moc_CasparDevice.cpp" \
    -lQt6Core -lQt6Gui -lQt6Network -lQt6Core5Compat

# The database oracle: DatabaseManager with its change scripts as resources,
# built as oracle/db_oracle.sh builds it.
sed -e 's/\${[A-Z_]*}/0/g' "$SRC/Common/Version.h.in" > "$OUT/Version.h"
{
    echo '<RCC><qresource prefix="/Scripts">'
    for f in "$SRC"/Core/Sql/*.sql; do
        echo "<file alias=\"Sql/$(basename "$f")\">$f</file>"
    done
    echo '</qresource></RCC>'
} > "$OUT/sql.qrc"
"$(dirname "$MOC")/rcc" -name sql "$OUT/sql.qrc" -o "$OUT/sql_qrc.cpp"
g++ -std=c++17 -O2 -DNDEBUG -w -fPIC -DCORE_LIBRARY -DCOMMON_LIBRARY \
    -I"$OUT" -I"$SRC/Core" -I"$SRC/Common" \
    $(pkg-config --cflags Qt6Sql Qt6Core) \
    "$HERE/perf_db_oracle.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$SRC/Common/Timecode.cpp" "$OUT/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$OUT/perf_db_oracle"

(cd "$ROOT" && cargo run -q --release -p caspar-perf --bin perf-fixtures -- "$OUT/fixtures")
QT_LOGGING_RULES="*.debug=false" "$OUT/perf_oracle" "$OUT/fixtures" > "$RESULT"
QT_LOGGING_RULES="*.debug=false" "$OUT/perf_db_oracle" "$OUT/fixtures" "$OUT/scratch" >> "$RESULT"
rm -rf "$OUT/scratch"
cat "$RESULT"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$OUT/ORIGINAL_COMMIT"
