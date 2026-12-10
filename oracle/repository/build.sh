#!/usr/bin/env bash
# Oracle for crates/caspar-repository: compiles the original src/Repository
# against Qt 6 and regenerates crates/caspar-repository/tests/data/rrup_golden.txt and
# differential.golden.
# Takes about six seconds: it waits out the original's reconnect timer.
#
#   oracle/repository/build.sh /path/to/casparcg-client
set -euo pipefail
CLIENT="${1:?usage: oracle/repository/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build/repository"
DATA="$ROOT/crates/caspar-repository/tests/data"
mkdir -p "$OUT"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

printf '#pragma once\n#define REPOSITORY_EXPORT\n' > "$OUT/Shared.h"
"$MOC" "$SRC/Repository/RrupDevice.h" -o "$OUT/moc_RrupDevice.cpp"
"$MOC" "$SRC/Repository/RepositoryDevice.h" -o "$OUT/moc_RepositoryDevice.cpp"
g++ -std=c++17 -fPIC -O1 -w -I"$OUT" -I"$SRC/Repository" -include "$OUT/Shared.h" \
    "$HERE/rrup_oracle.cpp" "$SRC/Repository/RrupDevice.cpp" "$SRC/Repository/RepositoryDevice.cpp" \
    "$SRC/Repository/Models/RepositoryChangeModel.cpp" \
    "$OUT/moc_RrupDevice.cpp" "$OUT/moc_RepositoryDevice.cpp" \
    -o "$OUT/rrup_oracle" $(pkg-config --cflags --libs Qt6Core Qt6Network Qt6Core5Compat)
QT_LOGGING_RULES='*.debug=false' "$OUT/rrup_oracle" "$DATA/rrup_script.txt" > "$DATA/rrup_golden.txt"
# Differential run (item 177): the random cases tests/differential.rs wrote.
g++ -std=c++17 -fPIC -O1 -w -I"$OUT" -I"$SRC/Repository" -include "$OUT/Shared.h" \
    "$HERE/differential_oracle.cpp" "$SRC/Repository/RrupDevice.cpp" "$SRC/Repository/RepositoryDevice.cpp" \
    "$SRC/Repository/Models/RepositoryChangeModel.cpp" \
    "$OUT/moc_RrupDevice.cpp" "$OUT/moc_RepositoryDevice.cpp" \
    -o "$OUT/differential_oracle" $(pkg-config --cflags --libs Qt6Core Qt6Network Qt6Core5Compat)
QT_LOGGING_RULES='*.debug=false' "$OUT/differential_oracle" "$DATA/differential.cases" > "$DATA/differential.golden"
git -C "$CLIENT" rev-parse HEAD > "$DATA/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$DATA/ORIGINAL_COMMIT"
echo "caspar-repository golden files regenerated"
