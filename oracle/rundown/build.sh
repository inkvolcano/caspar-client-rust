#!/usr/bin/env bash
# Build rundown_oracle from a checkout of the original C++ client and
# regenerate the rundown file compatibility corpus in
# crates/caspar-commands/tests/compat, then check it covers every property.
#
#   oracle/rundown/build.sh /path/to/casparcg-client
#
# Needs what oracle/commands/build.sh needs: Qt 6 development headers and moc
# (qt6-base-dev), Core5Compat (qt6-5compat-dev) and Boost headers
# (libboost-dev). Runs offscreen.
set -euo pipefail

CLIENT="${1:?usage: oracle/rundown/build.sh /path/to/casparcg-client}"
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

# The commands and everything they pull in, compiled once into objects (the
# slow part), then linked with the oracle.
OBJ="$OUT/obj"
mkdir -p "$OBJ"
SOURCES=("$SRC"/Core/Commands/*.cpp "$SRC/Core/CloneGroupRegistry.cpp"
         "$SRC/Core/Models/KeyValueModel.cpp" "$SRC/Common/Xml.cpp"
         "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp"
         "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp")
for header in "$SRC"/Core/Commands/*.h "$SRC/Core/CloneGroupRegistry.h" \
              "$SRC/Caspar/AmcpDevice.h" "$SRC/Caspar/CasparDevice.h"; do
    if grep -q Q_OBJECT "$header"; then
        name="$(basename "$header" .h)"
        "$MOC" "$header" -o "$OUT/moc_$name.cpp"
        SOURCES+=("$OUT/moc_$name.cpp")
    fi
done
OBJECTS=()
STALE=()
for source in "${SOURCES[@]}"; do
    object="$OBJ/$(basename "$(dirname "$source")")_$(basename "$source" .cpp).o"
    if [ ! -f "$object" ] || [ "$source" -nt "$object" ]; then
        STALE+=("$source" "$object")
    fi
    OBJECTS+=("$object")
done
# One compiler per core: more than that runs a small machine out of memory.
if [ "${#STALE[@]}" -gt 0 ]; then
    printf '"%s"\n' "${FLAGS[@]}" > "$OUT/flags.rsp"
    printf '%s\0' "${STALE[@]}" | xargs -0 -n 2 -P "$(nproc)" \
        sh -c 'g++ @"$0" -c "$1" -o "$2.tmp" && mv "$2.tmp" "$2"' "$OUT/flags.rsp"
fi

g++ "${FLAGS[@]}" -o "$OUT/rundown_oracle" "$HERE/rundown_oracle.cpp" "${OBJECTS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

export QT_QPA_PLATFORM=offscreen
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
COMPAT="$ROOT/crates/caspar-commands/tests/compat"
"$OUT/rundown_oracle" "$HERE/seeds.txt" "$COMPAT"

# Record which original the corpus came from.
git -C "$CLIENT" rev-parse HEAD > "$COMPAT/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$COMPAT/ORIGINAL_COMMIT"
python3 "$HERE/audit.py" "$CLIENT" "$COMPAT"
echo "corpus regenerated from $(cat "$COMPAT/ORIGINAL_COMMIT")"
