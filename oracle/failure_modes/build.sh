#!/usr/bin/env bash
# Failure-mode oracle (work item 144).
#
#   oracle/failure_modes/build.sh <casparcg-client checkout>
#
# Runs the original's own code on broken inputs and writes what it logs, shows
# and does to crates/caspar-e2e/tests/failure_modes/golden/original.txt, which
# tests/failure_modes/main.rs holds the port to. The inputs are the files in
# tests/failure_modes/fixtures; db-truncated.s3db is made here (a new database
# made by the original, cut after two pages).
#
# Needs Qt 6 with its SQLite driver and Boost:
#   apt install qt6-base-dev libqt6sql6-sqlite libboost-dev
# Linux only (/dev/full). Takes under a minute: three cases wait out SQLite's
# 5 s busy timeout, as the client does.
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/failure_modes/build.sh <casparcg-client checkout>}" && pwd)
SRC="$CLIENT/src"
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
CASES="$ROOT/crates/caspar-e2e/tests/failure_modes"
FIX="$CASES/fixtures"
BUILD="$HERE/build"
rm -rf "$BUILD"
mkdir -p "$BUILD"

# Version.h with DATABASE_VERSION from the client's own Version.h.in.
sed -e 's/\${[A-Z_]*}/0/g' "$SRC/Common/Version.h.in" > "$BUILD/Version.h"

{
    echo '<RCC><qresource prefix="/Scripts">'
    for f in "$SRC"/Core/Sql/*.sql; do
        echo "<file alias=\"Sql/$(basename "$f")\">$f</file>"
    done
    echo '</qresource></RCC>'
} > "$BUILD/sql.qrc"
/usr/lib/qt6/libexec/rcc -name sql "$BUILD/sql.qrc" -o "$BUILD/sql_qrc.cpp"

g++ -std=c++17 -O1 -fPIC -w -DCORE_LIBRARY -DCOMMON_LIBRARY \
    -I"$BUILD" -I"$SRC/Core" -I"$SRC/Common" -I"$SRC" \
    $(pkg-config --cflags Qt6Sql Qt6Core) \
    "$HERE/failure_modes_oracle.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/oracle"
ORACLE="$BUILD/oracle"
export QT_QPA_PLATFORM=offscreen

# A new database cut after its second page: the header is intact, the tables
# are not. Kept once made (its bytes depend on the SQLite version);
# REGENERATE_FIXTURES=1 makes it again.
"$ORACLE" fresh "$BUILD/whole.s3db" > /dev/null
if [ ! -f "$FIX/db-truncated.s3db" ] || [ "${REGENERATE_FIXTURES:-}" = 1 ]; then
    head -c 8192 "$BUILD/whole.s3db" > "$FIX/db-truncated.s3db"
fi

OUT="$CASES/golden/original.txt"
{
    echo "# Written by oracle/failure_modes/build.sh from the original client at $(git -C "$CLIENT" rev-parse --short=8 HEAD)."
    echo "# Each case: what the original logged ([W] qWarning, [C] qCritical, [F] qFatal), showed and did."
    for name in db-garbage db-truncated; do
        cp "$FIX/$name.s3db" "$BUILD/case.s3db"
        echo "== db $name"
        "$ORACLE" db "$BUILD/case.s3db"
    done
    cp "$BUILD/whole.s3db" "$BUILD/case.s3db"
    echo "== db-locked existing"
    "$ORACLE" db-locked "$BUILD/case.s3db"
    rm -f "$BUILD/case.s3db"
    echo "== db-locked new"
    "$ORACLE" db-locked "$BUILD/case.s3db"
    cp "$BUILD/whole.s3db" "$BUILD/case.s3db"
    echo "== db-locked-write existing"
    "$ORACLE" db-locked-write "$BUILD/case.s3db"
    for f in "$FIX"/rundown-*.xml; do
        echo "== rundown $(basename "$f")"
        "$ORACLE" rundown "$f"
    done
    for f in "$FIX"/config-*.config; do
        echo "== server-config $(basename "$f")"
        "$ORACLE" server-config "$f"
    done
    for size in 200 40000; do
        echo "== qfile-full $size"
        "$ORACLE" qfile-full $size
    done
} | sed "s|$FIX/||g; s|$BUILD/||g" > "$OUT"

echo "wrote $OUT"
