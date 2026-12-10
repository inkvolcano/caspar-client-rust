#!/usr/bin/env bash
# Differential oracle for the database (work item 169).
#
#   oracle/db_differential/build.sh <casparcg-client checkout> [extra seeds]
#
# Builds db_differential.cpp against the client's own DatabaseManager (as
# oracle/db does), has crates/caspar-db/tests/differential.rs write its random
# call sequences, runs each through the C++ manager, and writes the C++
# transcripts to crates/caspar-db/tests/differential/. `cargo test -p caspar-db
# --test differential` then holds the Rust port to them without Qt.
#
# With a second argument N, it then also runs N fresh random sequences (new
# seeds every run) live against the C++ binary and fails on the first
# difference, printing both dumps for the step that differs. Nothing is
# written for those.
#
# Needs Qt 6 with its SQLite driver:
#   apt install qt6-base-dev libqt6sql6-sqlite
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/db_differential/build.sh <casparcg-client checkout> [extra seeds]}" && pwd)
EXTRA=${2:-0}
SRC="$CLIENT/src"
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
OUT="$ROOT/crates/caspar-db/tests/differential"
BUILD="$HERE/build"
rm -rf "$BUILD"
mkdir -p "$BUILD/scripts"

sed -e 's/\${[A-Z_]*}/0/g' \
    -e 's/^#define DATABASE_VERSION .*/#include <QtCore\/QString>\nQString oracleDatabaseVersion();\n#define DATABASE_VERSION oracleDatabaseVersion()/' \
    "$SRC/Common/Version.h.in" > "$BUILD/Version.h"
{
    echo '<RCC><qresource prefix="/Scripts">'
    for f in "$SRC"/Core/Sql/*.sql; do
        echo "<file alias=\"Sql/$(basename "$f")\">$f</file>"
    done
    echo '</qresource></RCC>'
} > "$BUILD/sql.qrc"
/usr/lib/qt6/libexec/rcc -name sql "$BUILD/sql.qrc" -o "$BUILD/sql_qrc.cpp"

g++ -std=c++17 -O1 -fPIC -w -DCORE_LIBRARY -DCOMMON_LIBRARY \
    -I"$BUILD" -I"$SRC/Core" -I"$SRC/Common" \
    $(pkg-config --cflags Qt6Sql Qt6Core) \
    "$HERE/db_differential.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/db_differential"
ORACLE="$BUILD/db_differential"
export QT_QPA_PLATFORM=offscreen

# The fixed sequences: scripts from the Rust generator, transcripts from C++.
(cd "$ROOT" && DB_DIFF_WRITE_SCRIPTS="$BUILD/scripts" \
    cargo test -q -p caspar-db --test differential -- --ignored --exact write_the_scripts)
rm -rf "$OUT"
mkdir -p "$OUT"
for script in "$BUILD"/scripts/*.txt; do
    name=$(basename "$script")
    rm -f "$BUILD/run.db"
    {
        printf '# script sha256 %s\n' "$(sha256sum < "$script" | cut -c1-64)"
        "$ORACLE" "$BUILD/run.db" "$script"
    } > "$OUT/$name"
done
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT"
echo "C++ transcripts written to $OUT"

(cd "$ROOT" && cargo test -q -p caspar-db --test differential)

if [ "$EXTRA" -gt 0 ]; then
    (cd "$ROOT" && DB_DIFF_ORACLE="$ORACLE" DB_DIFF_SEEDS="$EXTRA" \
        cargo test -q -p caspar-db --test differential -- --ignored --exact live_random_sequences --nocapture)
fi
