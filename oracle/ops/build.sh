#!/bin/sh
# Builds ops_oracle against a checkout of the original client and writes the
# golden file the caspar-ops tests read.
#
#   oracle/ops/build.sh /path/to/casparcg-client
#
# Needs Qt 6 (apt install qt6-base-dev) and g++.
set -e
SRC=${1:?path to casparcg-client}/src
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${TMPDIR:-/tmp}/caspar-ops-oracle
mkdir -p "$OUT"
QT_INC=$(pkg-config --variable=includedir Qt6Core)
g++ -std=c++17 -fPIC -w -DWIDGETS_LIBRARY -DCORE_LIBRARY \
    -I"$SRC" -I"$SRC/Widgets" -I"$SRC/Core" -I"$SRC/Common" -I"$SRC/Core/Models" \
    $(pkg-config --cflags Qt6Core) -I"$QT_INC" -I"$QT_INC/QtSql" -I"$QT_INC/QtGui" -I"$QT_INC/QtWidgets" \
    "$HERE/ops_oracle.cpp" "$SRC/../tools/test-paths-stubs.cpp" "$SRC/Widgets/TemplateInstaller.cpp" \
    "$SRC/Core/Models/ConfigurationModel.cpp" "$SRC/Core/Models/DeviceModel.cpp" \
    -o "$OUT/ops_oracle" $(pkg-config --libs Qt6Core)
GOLDEN="$HERE/../../crates/caspar-ops/tests/golden"
"$OUT/ops_oracle" > "$GOLDEN/ops_oracle.txt"
git -C "$SRC/.." rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
pkg-config --modversion Qt6Core > "$GOLDEN/QT_VERSION"
echo "wrote crates/caspar-ops/tests/golden/ops_oracle.txt, ORIGINAL_COMMIT and QT_VERSION"
