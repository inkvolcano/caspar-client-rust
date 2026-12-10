#!/usr/bin/env bash
# Two clients on one database (work item 291).
#
#   oracle/two_clients_db/build.sh <casparcg-client checkout>
#
# Builds dbclient.cpp against the client's own DatabaseManager and the Rust
# client's examples/dbclient, then runs scenario.txt with every pair of them
# on one file (C++ and C++, C++ and Rust, Rust and C++, Rust and Rust) and
# writes crates/caspar-db/tests/two_clients/<pair>.txt. tests/two_clients.rs
# runs the same scenario inside the test and holds the Rust pair to the C++
# one except where crates/caspar-db/DIFFERENCES.md says otherwise.
#
# Needs Qt 6 with its SQLite driver (apt install qt6-base-dev libqt6sql6-sqlite)
# and python3. Takes about two minutes: several steps wait out SQLite's 5 s
# busy timeout, as the clients do.
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/two_clients_db/build.sh <casparcg-client checkout>}" && pwd)
SRC="$CLIENT/src"
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
OUT="$ROOT/crates/caspar-db/tests/two_clients"
BUILD="$HERE/build"
rm -rf "$BUILD"
mkdir -p "$BUILD" "$OUT"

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
    "$HERE/dbclient.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/dbclient"

(cd "$ROOT" && cargo build -q -p caspar-db --example dbclient)
RUST="$ROOT/target/debug/examples/dbclient"
CPP="$BUILD/dbclient"
COMMIT=$(git -C "$CLIENT" rev-parse --short=8 HEAD)

run() {
    python3 -I "$HERE/scenario.py" "$ROOT/crates/caspar-db/tests/two_clients/scenario.txt" "$BUILD/$1.s3db" "$2" "$3" \
        | { echo "# Written by oracle/two_clients_db/build.sh (C++ client at $COMMIT): A is $4, B is $5."; cat; } > "$OUT/$1.txt"
    echo "$1 done"
}
run cpp-cpp "$CPP" "$CPP" C++ C++ &
run cpp-rust "$CPP" "$RUST" C++ Rust &
run rust-cpp "$RUST" "$CPP" Rust C++ &
run rust-rust "$RUST" "$RUST" Rust Rust &
wait
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT"
