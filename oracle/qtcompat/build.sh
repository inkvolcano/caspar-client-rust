#!/bin/sh
# Oracle for crates/qtcompat: builds three
# small programs against Qt 6 and rewrites what the Rust side replays:
#   crates/qtcompat/src/qchar_tables.rs    QChar classes, case folding, colour names
#   crates/qtcompat/tests/golden/qt.txt    Qt's answers over a fixed corpus
#   crates/qtcompat/tests/golden/numbers.txt.gz  arg(double/float) and number('f'/'g')
# Needs g++, pkg-config and qt6-base-dev. Does not need the client sources.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$here/build"
mkdir -p "$build" "$root/crates/qtcompat/tests/golden"
flags="-std=c++17 -fPIC -O1 $(pkg-config --cflags Qt6Gui)"
libs=$(pkg-config --libs Qt6Gui)

g++ $flags "$here/qchar_tables.cpp" $libs -o "$build/qchar_tables"
"$build/qchar_tables" > "$root/crates/qtcompat/src/qchar_tables.rs"

g++ $flags "$here/qtcompat_oracle.cpp" $libs -o "$build/qtcompat_oracle"
QT_QPA_PLATFORM=offscreen "$build/qtcompat_oracle" > "$root/crates/qtcompat/tests/golden/qt.txt"
g++ $flags "$here/numbers.cpp" $libs -o "$build/numbers"
"$build/numbers" | gzip -9n > "$root/crates/qtcompat/tests/golden/numbers.txt.gz"
echo "wrote numbers.txt.gz and crates/qtcompat/src/qchar_tables.rs and crates/qtcompat/tests/golden/qt.txt"
