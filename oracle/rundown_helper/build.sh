#!/usr/bin/env bash
# Build the rundown-helper oracle from a checkout of the original C++ client
# and regenerate the golden file caspar-common's rundown_helper tests compare
# against.
#
#   oracle/rundown_helper/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers and moc (Debian/Ubuntu: qt6-base-dev
# qt6-5compat-dev libboost-dev) and the client's oscpack submodule
# (clone with --recurse-submodules) for its headers. Runs offscreen; nothing opens a window.
set -euo pipefail

CLIENT="${1:?usage: oracle/rundown_helper/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

INCLUDES=()
for dir in "$SRC" "$SRC"/*/ "$CLIENT/lib/oscpack" "$SRC/Core/Commands" "$SRC/Core/Models" "$SRC/Widgets/Rundown"; do
    INCLUDES+=(-I"$dir")
done
for module in "" QtCore QtGui QtWidgets QtNetwork QtSql QtCore5Compat; do
    INCLUDES+=(-I"$QTINC/$module")
done

g++ -std=c++17 -fPIC -O1 -w \
    -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY -DWIDGETS_LIBRARY -DOSC_LIBRARY -DGPI_LIBRARY \
    -DREPOSITORY_LIBRARY -DWEB_LIBRARY -DNDI_LIBRARY \
    "${INCLUDES[@]}" \
    -o "$OUT/rundown_helper_oracle" \
    "$HERE/rundown_helper_oracle.cpp" \
    "$SRC/Core/Models/ConfigurationModel.cpp" "$SRC/Core/Models/DeviceModel.cpp" "$SRC/Core/Models/FormatModel.cpp" \
    -lQt6Widgets -lQt6Gui -lQt6Core

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
"$OUT/rundown_helper_oracle" "$GOLDEN/rundown_helper.cases" > "$GOLDEN/rundown_helper.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/rundown_helper.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/rundown_helper.ORIGINAL_COMMIT"
echo "golden file regenerated from $(cat "$GOLDEN/rundown_helper.ORIGINAL_COMMIT")"
