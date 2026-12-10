#!/usr/bin/env bash
# Database compatibility oracle (work item 31).
#
#   oracle/db/build.sh <casparcg-client checkout, full history>
#
# Builds compat_oracle.cpp against the client's own DatabaseManager and writes
# crates/caspar-db/tests/compat/:
#   seeds/<name>.sql  every database, as `sqlite3 .dump` writes it
#   golden.tsv        per seed: sha256 of caspar_db::dump of the seed, what
#                     the current C++ client printed when it opened it, and
#                     sha256 of caspar_db::dump of what it left behind
#   open/<name>.txt   the full output for a few seeds, for reading
#
# Two kinds of seed:
#   fresh-<v>     a new database made by the release that had version <v>
#                 (releases.txt), then filled with data in every table
#   upgraded-<v>  fresh-209 upgraded by the client at version <v>, filled
#                 again at <v> - a venue that started on an old release and
#                 kept updating
#
# Needs Qt 6 with its SQLite driver and the sqlite3 shell:
#   apt install qt6-base-dev libqt6sql6-sqlite sqlite3
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/db/build.sh <casparcg-client checkout>}" && pwd)
SRC="$CLIENT/src"
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
OUT="$ROOT/crates/caspar-db/tests/compat"
BUILD="$HERE/build"
rm -rf "$BUILD"
mkdir -p "$BUILD/db"

# Version.h with DATABASE_VERSION read from the environment.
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
    "$HERE/compat_oracle.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/compat_oracle"

(cd "$ROOT" && cargo build -q -p caspar-db --example dbdump)
DUMP="$ROOT/target/debug/examples/dbdump"
ORACLE="$BUILD/compat_oracle"
export QT_QPA_PLATFORM=offscreen

rm -rf "$OUT"
mkdir -p "$OUT/seeds" "$OUT/open"
GOLDEN="$OUT/golden.tsv"
printf '# seed\tseed sha256\tC++ open output sha256\tafter-open sha256\tfirst line of output\n' > "$GOLDEN"

run() { "$@" > "$BUILD/run.txt" || { cat "$BUILD/run.txt" >&2; exit 1; }; }

# Opens seed <name> (already in $BUILD/db/<name>.db) with the current client.
record() {
    local name=$1 db="$BUILD/db/$1.db"
    sqlite3 "$db" .dump > "$OUT/seeds/$name.sql"
    local seed_sum
    seed_sum=$("$DUMP" "$db" | sha256sum | cut -c1-64)
    cp "$db" "$BUILD/open.db"
    ORACLE_DATABASE_VERSION=262 "$ORACLE" open "$BUILD/open.db" > "$BUILD/open.txt" || true
    local out_sum after_sum first
    out_sum=$(sha256sum < "$BUILD/open.txt" | cut -c1-64)
    after_sum=$("$DUMP" "$BUILD/open.db" | sha256sum | cut -c1-64)
    first=$(head -n1 "$BUILD/open.txt")
    printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$seed_sum" "$out_sum" "$after_sum" "$first" >> "$GOLDEN"
    case $name in fresh-209|fresh-217|fresh-240|fresh-262|upgraded-239|upgraded-261)
        cp "$BUILD/open.txt" "$OUT/open/$name.txt"
        "$DUMP" "$BUILD/open.db" > "$OUT/open/$name.dump" ;;
    esac
}

# Fresh databases of each release.
grep -v '^#' "$HERE/releases.txt" | while read -r version commit strip extra; do
    [ -n "$version" ] || continue
    [ "$extra" = "-" ] && extra=""
    git -C "$CLIENT" show "$commit:src/Core/Sql/Schema.sql" > "$BUILD/Schema-$version.sql"
    db="$BUILD/db/fresh-$version.db"
    if ! "$ORACLE" fresh "$db" "$BUILD/Schema-$version.sql" "$version" "$strip" "$extra" > "$BUILD/run.txt"; then
        # That release could not make a new database at all.
        printf '# fresh-%s: no database: %s\n' "$version" "$(head -c 300 "$BUILD/run.txt" | tr '\n\t' '  ')" >> "$GOLDEN"
        continue
    fi
    run "$ORACLE" fill "$db"
    record "fresh-$version"
done

# A venue that started on 209 and took every version since.
base="$BUILD/base.db"
run "$ORACLE" fresh "$base" "$BUILD/Schema-209.sql" 209 1 "INSERT INTO Configuration (Name, Value) VALUES('FontSize', '12')"
run "$ORACLE" fill "$base"
v=210
while [ $v -le 261 ]; do
    if ORACLE_DATABASE_VERSION=$v "$ORACLE" upgrade "$base" > "$BUILD/run.txt"; then
        cp "$base" "$BUILD/db/upgraded-$v.db"
        run "$ORACLE" fill "$BUILD/db/upgraded-$v.db"
        record "upgraded-$v"
    else
        echo "upgrade to $v failed: $(cat "$BUILD/run.txt")" >&2
        exit 1
    fi
    v=$((v + 1))
done

echo "compat golden files written to $OUT"
