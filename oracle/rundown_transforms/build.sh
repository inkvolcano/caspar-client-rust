#!/usr/bin/env bash
# Build transforms_oracle from a checkout of the original C++ client and
# regenerate crates/caspar-rundown/tests/golden/transforms.golden.
#
#   oracle/rundown_transforms/build.sh /path/to/casparcg-client
#
# Needs what oracle/commands needs: Qt 6 development headers and moc
# (qt6-base-dev), Core5Compat (qt6-5compat-dev) and Boost headers
# (libboost-dev).
#
# RundownTreeWidget::absorbTransforms, ::extractTransforms and the
# getTransformFromCommand helper are cut out of the original
# RundownTreeWidget.cpp unchanged and compiled against the original commands;
# transforms_oracle.cpp supplies the few widget classes they touch.
set -euo pipefail

CLIENT="${1:?usage: oracle/rundown_transforms/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

# The three functions, verbatim: from their first line to the first line that
# is a lone closing brace.
TREE="$SRC/Widgets/Rundown/RundownTreeWidget.cpp"
{
    echo "// Cut from $(basename "$TREE") by build.sh. Do not edit."
    for start in '^static TransformData\* getTransformFromCommand' \
                 '^void RundownTreeWidget::absorbTransforms\(\)' \
                 '^void RundownTreeWidget::extractTransforms\(\)'; do
        n="$(grep -nE "$start" "$TREE" | head -1 | cut -d: -f1)"
        [ -n "$n" ] || { echo "not found in $TREE: $start" >&2; exit 1; }
        echo "#line $n \"RundownTreeWidget.cpp\""
        # awk alone: `tail | awk '...exit'` dies of SIGPIPE under pipefail.
        awk -v n="$n" 'NR >= n { print } NR >= n && /^}$/ { exit }' "$TREE"
    done
} > "$OUT/original_transforms.inc"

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

g++ "${FLAGS[@]}" -o "$OUT/transforms_oracle" \
    "$HERE/transforms_oracle.cpp" \
    "$SRC"/Core/Commands/*.cpp "$SRC/Core/CloneGroupRegistry.cpp" \
    "$SRC"/Core/Models/KeyValueModel.cpp "$SRC/Core/Models/LibraryModel.cpp" \
    "$SRC/Common/Xml.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "${MOCS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
GOLDEN="$ROOT/crates/caspar-rundown/tests/golden"
"$OUT/transforms_oracle" "$GOLDEN/transforms.cases" > "$GOLDEN/transforms.golden"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "transforms.golden regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
