#!/usr/bin/env bash
# Build the three oracles the AMCP differential tests talk to, without
# regenerating any golden file:
#
#   oracle/differential_amcp/build.sh /path/to/casparcg-client [out-dir]
#
# It compiles oracle/amcp_oracle.cpp, oracle/playout/playout_oracle.cpp and
# oracle/playout-control/control_oracle.cpp exactly as their own build.sh do,
# into out-dir (default oracle/differential_amcp/build), and prints the
# environment the tests read:
#
#   AMCP_ORACLE=.../amcp_oracle PLAYOUT_ORACLE=.../playout_oracle \
#   CONTROL_ORACLE=.../control_oracle cargo test -p caspar-amcp -p caspar-playout --test differential
#
# Needs qt6-base-dev, qt6-5compat-dev and libboost-dev.
set -euo pipefail

CLIENT="${1:?usage: oracle/differential_amcp/build.sh /path/to/casparcg-client [out-dir]}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ORACLE="$(cd "$HERE/.." && pwd)"
OUT="${2:-$HERE/build}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O1 -w
       -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
       -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat" -I"$QTINC/QtSql")
LIBS=(-lQt6Core -lQt6Network -lQt6Core5Compat)

MOCS=()
for header in Caspar/AmcpDevice.h Caspar/CasparDevice.h Core/Commands/AbstractCommand.h \
              Core/Commands/TemplateCommand.h Core/Commands/SolidColorCommand.h Core/CloneGroupRegistry.h; do
    name="$(basename "$header" .h)"
    if grep -q Q_OBJECT "$SRC/$header"; then
        "$MOC" "$SRC/$header" -o "$OUT/moc_$name.cpp"
        MOCS+=("$OUT/moc_$name.cpp")
    fi
done

DEVICE=("$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" "$SRC/Caspar/Models/"*.cpp
        "$SRC/Common/Timecode.cpp" "$OUT/moc_AmcpDevice.cpp" "$OUT/moc_CasparDevice.cpp")

g++ "${FLAGS[@]}" -o "$OUT/amcp_oracle" "$ORACLE/amcp_oracle.cpp" "${DEVICE[@]}" "${LIBS[@]}" &
g++ "${FLAGS[@]}" -o "$OUT/control_oracle" "$ORACLE/playout-control/control_oracle.cpp" "${DEVICE[@]}" "${LIBS[@]}" &
g++ "${FLAGS[@]}" -o "$OUT/playout_oracle" "$ORACLE/playout/playout_oracle.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" "$SRC/Caspar/Models/"*.cpp \
    "$SRC/Common/Timecode.cpp" "$SRC/Common/Xml.cpp" \
    "$SRC/Core/Commands/AbstractCommand.cpp" "$SRC/Core/Commands/AbstractProperties.cpp" "$SRC/Core/Commands/TransformData.cpp" \
    "$SRC/Core/Commands/TemplateCommand.cpp" "$SRC/Core/Commands/SolidColorCommand.cpp" \
    "$SRC/Core/Models/KeyValueModel.cpp" "$SRC/Core/CloneGroupRegistry.cpp" \
    "${MOCS[@]}" "${LIBS[@]}" &
wait %1 && wait %2 && wait %3

echo "AMCP_ORACLE=$OUT/amcp_oracle"
echo "PLAYOUT_ORACLE=$OUT/playout_oracle"
echo "CONTROL_ORACLE=$OUT/control_oracle"
