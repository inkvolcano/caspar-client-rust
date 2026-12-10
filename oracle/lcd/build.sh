#!/usr/bin/env bash
# Builds the LCD oracle (Qt 6 Widgets only: qt6-base-dev, cmake, ninja) and
# rewrites the QLCDNumber pictures in
# crates/caspar-panel-status/tests/golden/lcd/ from cases.txt there.
#
#   oracle/lcd/build.sh
#
# The cases are written by gen_cases.py (seeded, so the file is the same each
# run); cargo test -p caspar-panel-status --test lcd_oracle compares lcd.rs
# with the pictures.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="$ROOT/target/oracle/lcd"
GOLDEN="$ROOT/crates/caspar-panel-status/tests/golden/lcd"
cmake -S "$HERE" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$BUILD" > /dev/null
mkdir -p "$GOLDEN"
python3 "$HERE/gen_cases.py" > "$GOLDEN/cases.txt"
rm -f "$GOLDEN"/*.png
"$BUILD/lcd_oracle" "$GOLDEN/cases.txt" "$GOLDEN"
qmake6 -query QT_VERSION > "$GOLDEN/QT_VERSION" 2> /dev/null || pkg-config --modversion Qt6Widgets > "$GOLDEN/QT_VERSION"
echo "wrote $(ls "$GOLDEN"/*.png | wc -l) pictures to crates/caspar-panel-status/tests/golden/lcd"
