#!/usr/bin/env bash
# Reverse compatibility oracle (work item 90): the C++ client reads what the
# Rust client writes, so a venue can go back.
#
#   oracle/reverse/build.sh <casparcg-client checkout>
#
# Builds small programs from the client's own, unchanged sources, feeds them
# what the Rust crates write, and records what they read. Each part checks
# that the C++ client reads the Rust output exactly as it reads its own, and
# fails (exit 1) if not. The Rust tests (tests/reverse.rs in each crate) then
# hold the Rust side to these transcripts in ordinary CI.
#
#   database   crates/caspar-db/tests/reverse/
#   rundowns   crates/caspar-commands/tests/reverse/   (files, clipboard, presets)
#   presets    crates/caspar-panel-library/tests/reverse/   (Export Preset files)
#   settings   crates/caspar-settings/tests/reverse/   (Push QSettings, layout presets)
#
# Needs: apt install qt6-base-dev qt6-5compat-dev libqt6sql6-sqlite libboost-dev
# Registry and plist settings need Qt on Windows and macOS: see
# .github/workflows/reverse-native.yml.
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/reverse/build.sh <casparcg-client checkout>}" && pwd)
SRC="$CLIENT/src"
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BUILD="$HERE/build"
rm -rf "$BUILD"
mkdir -p "$BUILD/rust"
export QT_QPA_PLATFORM=offscreen
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
COMMIT=$(git -C "$CLIENT" rev-parse HEAD 2>/dev/null || echo unknown)
FAILED=0

fail() { echo "REVERSE MISMATCH: $*" >&2; FAILED=1; }

# Compares two files; on a difference prints the first lines of the diff.
same() {
    if ! cmp -s "$1" "$2"; then
        fail "$3"
        diff -u "$1" "$2" | head -40 >&2 || true
    fi
}

# --- database ------------------------------------------------------------------

DBOUT="$ROOT/crates/caspar-db/tests/reverse"
mkdir -p "$DBOUT"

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
    "$HERE/db_reverse.cpp" "$SRC/Core/DatabaseManager.cpp" "$SRC"/Core/Models/*.cpp \
    "$SRC/Common/Playout.cpp" "$BUILD/sql_qrc.cpp" \
    $(pkg-config --libs Qt6Sql Qt6Core) -o "$BUILD/db_reverse"

# The session script comes from the Rust test; write it out first.
(cd "$ROOT" && cargo build -q -p caspar-db --example dbdump)
DUMP="$ROOT/target/debug/examples/dbdump"
(cd "$ROOT" && REVERSE_SESSION_ONLY="$DBOUT/session.txt" cargo test -q -p caspar-db --test reverse \
    write_the_session_script -- --exact --ignored >/dev/null)

"$BUILD/db_reverse" session "$BUILD/cpp-session.db" "$DBOUT/session.txt" > "$BUILD/cpp-session.log"
"$DUMP" "$BUILD/cpp-session.db" > "$DBOUT/cpp-session.dump"

# The Rust session (the test fails here if it differs from the C++ one; carry on
# so every part is reported).
(cd "$ROOT" && REVERSE_OUT="$BUILD/rust" cargo test -q -p caspar-db --test reverse \
    the_rust_session_leaves_the_database_the_cpp_session_leaves >/dev/null 2>&1) ||
    fail "database: the Rust session's database differs from the C++ session's (see target/reverse-rust-session.dump)"
same "$DBOUT/cpp-session.dump" "$BUILD/rust/rust-session.dump" "database dump"

cp "$BUILD/rust/rust-session.db" "$BUILD/open-rust.db"
cp "$BUILD/cpp-session.db" "$BUILD/open-cpp.db"
"$BUILD/db_reverse" open "$BUILD/open-rust.db" > "$DBOUT/cpp-reads-rust.txt"
"$BUILD/db_reverse" open "$BUILD/open-cpp.db" > "$BUILD/cpp-reads-cpp.txt"
same "$BUILD/cpp-reads-cpp.txt" "$DBOUT/cpp-reads-rust.txt" "database: C++ reads the Rust database differently from its own"
echo "$COMMIT" > "$DBOUT/ORIGINAL_COMMIT"
echo "database: done"

# --- rundown XML: files, clipboard, presets, undo ------------------------------

RDOUT="$ROOT/crates/caspar-commands/tests/reverse"
mkdir -p "$RDOUT"
QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC=/usr/lib/qt6/libexec/moc
CFLAGS=(-std=c++17 -fPIC -O1 -w
        -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
        -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC"
        -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets"
        -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat")
MOCS=()
for header in "$SRC"/Core/Commands/*.h "$SRC/Core/CloneGroupRegistry.h" \
              "$SRC/Caspar/AmcpDevice.h" "$SRC/Caspar/CasparDevice.h"; do
    if grep -q Q_OBJECT "$header"; then
        name="$(basename "$header" .h)"
        "$MOC" "$header" -o "$BUILD/moc_$name.cpp"
        MOCS+=("$BUILD/moc_$name.cpp")
    fi
done
g++ "${CFLAGS[@]}" -o "$BUILD/rundown_reverse" \
    "$HERE/rundown_reverse.cpp" \
    "$SRC"/Core/Commands/*.cpp "$SRC/Core/CloneGroupRegistry.cpp" \
    "$SRC"/Core/Models/KeyValueModel.cpp "$SRC/Common/Xml.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "${MOCS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

(cd "$ROOT" && REVERSE_RUNDOWNS="$BUILD/rust/rundowns.docs" cargo test -q -p caspar-commands --test reverse \
    write_what_the_rust_client_writes -- --exact --ignored >/dev/null)
"$BUILD/rundown_reverse" reread "$BUILD/rust/rundowns.docs" > "$RDOUT/cpp-rereads.docs"
same "$BUILD/rust/rundowns.docs" "$RDOUT/cpp-rereads.docs" "rundowns: C++ wrote back something other than what the Rust client wrote"
echo "$COMMIT" > "$RDOUT/ORIGINAL_COMMIT"
echo "rundowns: $(grep -c '^=== ' "$RDOUT/cpp-rereads.docs") documents"

# --- settings: Push QSettings (INI), layout presets, Export Preset files ---------

STOUT="$ROOT/crates/caspar-settings/tests/reverse"
PROUT="$ROOT/crates/caspar-panel-library/tests/reverse"
mkdir -p "$STOUT/ini" "$PROUT"
g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$BUILD/settings_reverse" "$HERE/settings_reverse.cpp" -lQt6Core

(cd "$ROOT" && REVERSE_SETTINGS="$BUILD/rust/settings" cargo test -q -p caspar-settings --test reverse \
    write_what_the_rust_client_writes -- --exact --ignored >/dev/null)
rm -f "$STOUT"/ini/*
for ini in "$BUILD"/rust/settings/*.ini; do
    name=$(basename "$ini" .ini)
    cp "$ini" "$STOUT/ini/$name.ini"
    "$BUILD/settings_reverse" ini-read "$ini" > "$STOUT/ini/$name.qt"
    same "$BUILD/rust/settings/$name.expected" "$STOUT/ini/$name.qt" "settings: Qt reads $name.ini differently from what the Rust client wrote"
    if [ -f "$BUILD/rust/settings/$name.expected-push" ]; then
        "$BUILD/settings_reverse" push-load "$ini" > "$STOUT/ini/$name.push"
        same "$BUILD/rust/settings/$name.expected-push" "$STOUT/ini/$name.push" "settings: Push loads $name.ini differently"
    fi
done
cp "$BUILD/rust/settings/layout.txt" "$STOUT/layout.txt"
"$BUILD/settings_reverse" layout-read "$STOUT/layout.txt" > "$STOUT/layout.qt"
same "$BUILD/rust/settings/layout.expected" "$STOUT/layout.qt" "layout presets: LayoutPreset::deserialise reads other values"
echo "$COMMIT" > "$STOUT/ORIGINAL_COMMIT"
echo "settings: $(ls "$STOUT"/ini/*.ini | wc -l) INI files, $(wc -l < "$STOUT/layout.txt") layout presets"

(cd "$ROOT" && REVERSE_PRESETS="$BUILD/rust/presets" cargo test -q -p caspar-panel-library --test reverse \
    write_what_the_rust_client_exports -- --exact --ignored >/dev/null)
files=()
while IFS= read -r f; do files+=("$BUILD/rust/presets/$f"); done < "$BUILD/rust/presets/ORDER"
"$BUILD/settings_reverse" preset-import "${files[@]}" > "$PROUT/cpp-imports.txt"
echo "$COMMIT" > "$PROUT/ORIGINAL_COMMIT"
echo "presets: $(grep -c '^preset ' "$PROUT/cpp-imports.txt") imported"

# --- rundown versions and as-run logs ---------------------------------------------

FLOUT="$ROOT/crates/caspar-ops/tests/reverse"
mkdir -p "$FLOUT"
g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$BUILD/files_reverse" "$HERE/files_reverse.cpp" -lQt6Core
(cd "$ROOT" && REVERSE_FILES="$BUILD/rust/files" cargo test -q -p caspar-ops --test reverse \
    write_what_the_rust_client_leaves -- --exact --ignored >/dev/null)
{
    for names in "$BUILD"/rust/files/versions-*.names; do
        rundown=$(cat "${names%.names}.rundown")
        echo "=== versions $rundown"
        "$BUILD/files_reverse" versions "$rundown" "$names"
    done
    echo "=== asrun"
    read -r today keep < "$BUILD/rust/files/asrun.today"
    "$BUILD/files_reverse" asrun "$today" "$keep" "$BUILD/rust/files/asrun.names"
} > "$FLOUT/cpp-reads.txt"
echo "$COMMIT" > "$FLOUT/ORIGINAL_COMMIT"
(cd "$ROOT" && cargo test -q -p caspar-ops --test reverse >/dev/null 2>&1) ||
    fail "rundown versions / as-run: the C++ client finds other files than the Rust client left (cargo test -p caspar-ops --test reverse)"
echo "files: rundown versions and as-run logs"


# The Rust tests against the transcripts just written.
(cd "$ROOT" && cargo test -q -p caspar-db -p caspar-commands -p caspar-settings -p caspar-panel-library \
    --test reverse >/dev/null 2>&1) || fail "a tests/reverse.rs failed against the new transcripts"

if [ "$FAILED" -ne 0 ]; then
    echo "reverse compatibility: MISMATCHES (see above)" >&2
    exit 1
fi
echo "reverse compatibility: the C++ client reads everything the Rust client wrote"
