#!/bin/sh
# Builds oracle/db_oracle.cpp against the original client's DatabaseManager and
# regenerates the golden files caspar-db's tests compare against.
#
#   oracle/db_oracle.sh <path to a casparcg-client checkout>
#
# Needs Qt 6 with its SQLite driver: apt install qt6-base-dev libqt6sql6-sqlite
set -eu

SRC=$(cd "$1" && pwd)/src
ROOT=$(cd "$(dirname "$0")/.." && pwd)
GOLDEN="$ROOT/crates/caspar-db/tests/golden"
BUILD=$(mktemp -d)
trap 'rm -rf "$BUILD"' EXIT

# Version.h as the client's CMake writes it; only DATABASE_VERSION is used.
sed -e 's/\${[A-Z_]*}/0/g' "$SRC/Common/Version.h.in" > "$BUILD/Version.h"

# The change scripts as Qt resources, under the same paths the client uses.
{
    echo '<RCC><qresource prefix="/Scripts">'
    for f in "$SRC"/Core/Sql/*.sql; do
        echo "<file alias=\"Sql/$(basename "$f")\">$f</file>"
    done
    echo '</qresource></RCC>'
} > "$BUILD/sql.qrc"
/usr/lib/qt6/libexec/rcc -name sql "$BUILD/sql.qrc" -o "$BUILD/sql_qrc.cpp"

g++ -std=c++17 -O1 -fPIC -DCORE_LIBRARY -DCOMMON_LIBRARY \
    -I"$BUILD" -I"$SRC/Core" -I"$SRC/Common" \
    $(pkg-config --cflags Qt6Sql Qt6Core) \
    "$ROOT/oracle/db_oracle.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/db_oracle"

DUMP="$ROOT/target/debug/examples/dbdump"
(cd "$ROOT" && cargo build -q -p caspar-db --example dbdump)

mkdir -p "$GOLDEN"
export QT_QPA_PLATFORM=offscreen

# A new database.
"$BUILD/db_oracle" init "$BUILD/new.db" > "$BUILD/out.txt" || true
cp "$BUILD/out.txt" "$GOLDEN/init-new.txt"
"$DUMP" "$BUILD/new.db" > "$GOLDEN/init-new.dump"

# Every starting version: Schema.sql claiming to be <v>, then initialize().
: > "$GOLDEN/upgrade.txt"
v=207
while [ $v -le 262 ]; do
    rm -f "$BUILD/up.db"
    "$BUILD/db_oracle" seed "$BUILD/up.db" $v
    if "$BUILD/db_oracle" init "$BUILD/up.db" > "$BUILD/out.txt"; then :; fi
    # One line per version: the oracle's output with each newline written as \\n.
    result=$(awk 'BEGIN { ORS = "\\n" } { print }' "$BUILD/out.txt")
    sum=$("$DUMP" "$BUILD/up.db" | sha256sum | cut -c1-64)
    printf '%s\t%s\t%s\n' "$v" "$sum" "$result" >> "$GOLDEN/upgrade.txt"
    case $v in 209|210|239|250) "$DUMP" "$BUILD/up.db" > "$GOLDEN/upgrade-$v.dump" ;; esac
    v=$((v + 1))
done

# The call script, and the database it leaves behind.
rm -f "$BUILD/api.db"
"$BUILD/db_oracle" api "$BUILD/api.db" > "$GOLDEN/api.txt"
"$DUMP" "$BUILD/api.db" > "$GOLDEN/api.dump"

# A database written by the C++ client, for the Rust port to open as found.
cp "$BUILD/api.db" "$ROOT/crates/caspar-db/tests/fixtures/written-by-cpp.db"

echo "golden files written to $GOLDEN"
