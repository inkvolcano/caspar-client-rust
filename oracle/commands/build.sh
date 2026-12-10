#!/usr/bin/env bash
# Build commands_oracle from a checkout of the original C++ client and
# regenerate the golden files of crates/caspar-commands.
#
#   oracle/commands/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers and moc (qt6-base-dev), Core5Compat
# (qt6-5compat-dev) and Boost 1.83 headers (libboost-dev), the Boost the
# original's Windows build downloads.
set -euo pipefail

CLIENT="${1:?usage: oracle/commands/build.sh /path/to/casparcg-client}"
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
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets"
       -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat")

MOCS=()
for header in "$SRC"/Core/Commands/*.h "$SRC/Core/CloneGroupRegistry.h" \
              "$SRC/Caspar/AmcpDevice.h" "$SRC/Caspar/CasparDevice.h"; do
    if grep -q Q_OBJECT "$header"; then
        name="$(basename "$header" .h)"
        "$MOC" "$header" -o "$OUT/moc_$name.cpp"
        MOCS+=("$OUT/moc_$name.cpp")
    fi
done

g++ "${FLAGS[@]}" -o "$OUT/commands_oracle" \
    "$HERE/commands_oracle.cpp" \
    "$SRC"/Core/Commands/*.cpp "$SRC/Core/CloneGroupRegistry.cpp" \
    "$SRC"/Core/Models/KeyValueModel.cpp "$SRC/Common/Xml.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "${MOCS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
GOLDEN="$ROOT/crates/caspar-commands/tests/golden"
for mode in ptree get write rundown template color; do
    "$OUT/commands_oracle" "$mode" "$GOLDEN/$mode.cases" > "$GOLDEN/$mode.golden"
done

# Record which original the golden files came from.
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden files regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
