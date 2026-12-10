#!/usr/bin/env bash
# Build clone_sync_oracle from a checkout of the original C++ client and
# regenerate crates/caspar-rundown/tests/golden/clone_sync.golden.
#
#   oracle/clone_sync/build.sh /path/to/casparcg-client
#
# Needs what oracle/commands needs: Qt 6 development headers and moc
# (qt6-base-dev), Core5Compat (qt6-5compat-dev) and Boost headers
# (libboost-dev).
#
# The original commands and CloneGroupRegistry are compiled unmodified.
# RundownWidgetHelper::setupCloneSupport, which every rundown item widget
# calls on its command and which queues the clone group sync, is cut out of
# RundownWidgetHelper.h unchanged; clone_sync_oracle.cpp supplies the badge
# helpers it calls.
set -euo pipefail

CLIENT="${1:?usage: oracle/clone_sync/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

# setupCloneSupport, verbatim: from its first line to the first line that is
# the function's closing brace (four spaces of indent in the header).
HELPER="$SRC/Widgets/Rundown/RundownWidgetHelper.h"
n="$(grep -nE '^    inline void setupCloneSupport\(' "$HELPER" | head -1 | cut -d: -f1)"
[ -n "$n" ] || { echo "setupCloneSupport not found in $HELPER" >&2; exit 1; }
{
    echo "// Cut from $(basename "$HELPER") by build.sh. Do not edit."
    echo "#line $n \"RundownWidgetHelper.h\""
    tail -n "+$n" "$HELPER" | awk '{ print } /^    }$/ { exit }'
} > "$OUT/original_setup_clone_support.inc"

FLAGS=(-std=c++17 -fPIC -O1 -w
       -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
       -I"$SRC/Caspar" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC" -I"$OUT"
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

g++ "${FLAGS[@]}" -o "$OUT/clone_sync_oracle" \
    "$HERE/clone_sync_oracle.cpp" \
    "$SRC"/Core/Commands/*.cpp "$SRC/Core/CloneGroupRegistry.cpp" \
    "$SRC"/Core/Models/KeyValueModel.cpp "$SRC/Common/Xml.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "${MOCS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
GOLDEN="$ROOT/crates/caspar-rundown/tests/golden"
"$OUT/clone_sync_oracle" "$GOLDEN/clone_sync.cases" > "$GOLDEN/clone_sync.golden"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/clone_sync.ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/clone_sync.ORIGINAL_COMMIT"
echo "clone_sync.golden regenerated from $(cat "$GOLDEN/clone_sync.ORIGINAL_COMMIT")"
