#!/usr/bin/env bash
# Differential test of rundown XML against the original C++ client (item 166).
#
#   oracle/rundown_diff/build.sh /path/to/casparcg-client [cases] [seed]
#
# Builds rundown_diff from the original's Core/Commands (as oracle/rundown
# does), then runs crates/caspar-rundown/tests/differential_xml.rs live
# against it: <cases> random rundowns (default 2000) from <seed> (default a
# fresh one, printed so a failure can be replayed). Afterwards it regenerates
# the fixed-seed golden the test checks without the C++ client
# (crates/caspar-rundown/tests/golden/differential_xml.docs.gz).
#
# Needs qt6-base-dev, qt6-5compat-dev and libboost-dev. Runs offscreen.
set -euo pipefail

# The golden pins the x86-64 build of the original: out-of-range float to int
# casts (<grid>) give INT_MIN there but saturate on arm64. See
# crates/caspar-commands/DIFFERENCES.md.
if [ "$(uname -m)" != "x86_64" ]; then
    echo "oracle/rundown_diff: run on x86-64; arm64 builds of the original convert <grid> differently" >&2
    exit 1
fi

CLIENT="${1:?usage: oracle/rundown_diff/build.sh /path/to/casparcg-client [cases] [seed]}"
CASES="${2:-2000}"
SEED="${3:-$(date +%s%N)}"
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

g++ "${FLAGS[@]}" -o "$OUT/rundown_diff" "$HERE/rundown_diff.cpp" "${OBJECTS[@]}" \
    -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat

export QT_QPA_PLATFORM=offscreen
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
export RUNDOWN_DIFF_ORACLE="$OUT/rundown_diff"

echo "rundown_diff: $CASES random rundowns from seed $SEED"
(cd "$ROOT" && RUNDOWN_DIFF_CASES="$CASES" RUNDOWN_DIFF_SEED="$SEED" \
    cargo test -q -p caspar-rundown --test differential_xml live_against_the_original -- --ignored --exact --nocapture)

# The fixed-seed golden for CI.
(cd "$ROOT" && RUNDOWN_DIFF_BLESS=1 \
    cargo test -q -p caspar-rundown --test differential_xml live_against_the_original -- --ignored --exact --nocapture)
git -C "$CLIENT" rev-parse HEAD > "$ROOT/crates/caspar-rundown/tests/golden/differential_xml.ORIGINAL_COMMIT" 2>/dev/null ||
    echo unknown > "$ROOT/crates/caspar-rundown/tests/golden/differential_xml.ORIGINAL_COMMIT"
