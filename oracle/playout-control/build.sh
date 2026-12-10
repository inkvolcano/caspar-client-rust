#!/usr/bin/env bash
# Build control_oracle from a checkout of the original C++ client and
# regenerate the mixer/control items' golden file.
#
#   oracle/playout-control/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers, moc and Core5Compat.
set -euo pipefail

CLIENT="${1:?usage: oracle/playout-control/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$ROOT/oracle/build/playout-control"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O1 -w
       -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
       -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat" -I"$QTINC/QtSql")

"$MOC" "$SRC/Caspar/AmcpDevice.h" -o "$OUT/moc_AmcpDevice.cpp"
"$MOC" "$SRC/Caspar/CasparDevice.h" -o "$OUT/moc_CasparDevice.cpp"

g++ "${FLAGS[@]}" -o "$OUT/control_oracle" \
    "$HERE/control_oracle.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "$OUT/moc_AmcpDevice.cpp" "$OUT/moc_CasparDevice.cpp" \
    -lQt6Core -lQt6Network -lQt6Core5Compat

GOLDEN="$ROOT/crates/caspar-playout/tests/golden"
"$OUT/control_oracle" "$GOLDEN/control.cases" > "$GOLDEN/control.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/CONTROL_ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/CONTROL_ORIGINAL_COMMIT"
echo "control golden file regenerated from $(cat "$GOLDEN/CONTROL_ORIGINAL_COMMIT")"
