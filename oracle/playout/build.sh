#!/usr/bin/env bash
# Build the playout oracle from a checkout of the original C++ client and
# regenerate the golden file caspar-playout's tests compare against.
#
#   oracle/playout/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers, moc, Core5Compat and Boost headers
# (Debian/Ubuntu: qt6-base-dev qt6-5compat-dev libboost-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/playout/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O1 -w
       -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
       -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat" -I"$QTINC/QtSql")

MOCS=()
for header in Caspar/AmcpDevice.h Caspar/CasparDevice.h Core/Commands/AbstractCommand.h \
              Core/Commands/TemplateCommand.h Core/Commands/SolidColorCommand.h Core/CloneGroupRegistry.h; do
    name="$(basename "$header" .h)"
    if grep -q Q_OBJECT "$SRC/$header"; then
        "$MOC" "$SRC/$header" -o "$OUT/moc_$name.cpp"
        MOCS+=("$OUT/moc_$name.cpp")
    fi
done

g++ "${FLAGS[@]}" -o "$OUT/playout_oracle" \
    "$HERE/playout_oracle.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" "$SRC/Common/Xml.cpp" \
    "$SRC/Core/Commands/AbstractCommand.cpp" "$SRC/Core/Commands/AbstractProperties.cpp" "$SRC/Core/Commands/TransformData.cpp" \
    "$SRC/Core/Commands/TemplateCommand.cpp" "$SRC/Core/Commands/SolidColorCommand.cpp" \
    "$SRC/Core/Models/KeyValueModel.cpp" "$SRC/Core/CloneGroupRegistry.cpp" \
    "${MOCS[@]}" \
    -lQt6Core -lQt6Network -lQt6Core5Compat

GOLDEN="$ROOT/crates/caspar-playout/tests/golden"
"$OUT/playout_oracle" "$GOLDEN/media.cases" > "$GOLDEN/media.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden file regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
