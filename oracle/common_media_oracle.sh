#!/bin/sh
# Builds oracle/common_media_oracle.cpp against the original client's headers
# and Qt 6, and writes the golden file the Rust test compares against.
#   apt install qt6-base-dev qt6-5compat-dev g++
#   oracle/common_media_oracle.sh /path/to/casparcg-client
set -eu
SRC="${1:?path to a checkout of inkvolcano/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
QT=/usr/include/x86_64-linux-gnu/qt6
OUT="${TMPDIR:-/tmp}/common_media_oracle"
g++ -std=c++17 -fPIC -O1 "$HERE/common_media_oracle.cpp" -o "$OUT" \
    -I"$SRC/src" -I"$QT" -I"$QT/QtCore" -I"$QT/QtGui" -lQt6Gui -lQt6Core
mkdir -p "$HERE/../crates/caspar-common/tests/golden"
"$OUT" > "$HERE/../crates/caspar-common/tests/golden/common_media.txt"
echo "wrote crates/caspar-common/tests/golden/common_media.txt"
