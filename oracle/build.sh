#!/usr/bin/env bash
# Build the oracle from a checkout of the original C++ client and regenerate
# the golden files the Rust tests compare against.
#
#   oracle/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers, moc and Core5Compat
# (Debian/Ubuntu: qt6-base-dev qt6-5compat-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
OUT="$HERE/build"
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

g++ "${FLAGS[@]}" -o "$OUT/amcp_oracle" \
    "$HERE/amcp_oracle.cpp" \
    "$SRC/Caspar/AmcpDevice.cpp" "$SRC/Caspar/CasparDevice.cpp" \
    "$SRC/Caspar/Models/"*.cpp "$SRC/Common/Timecode.cpp" \
    "$OUT/moc_AmcpDevice.cpp" "$OUT/moc_CasparDevice.cpp" \
    -lQt6Core -lQt6Network -lQt6Core5Compat

GOLDEN="$ROOT/crates/caspar-amcp/tests/golden"
"$OUT/amcp_oracle" commands "$GOLDEN/commands.cases" > "$GOLDEN/commands.golden"
"$OUT/amcp_oracle" replies  "$GOLDEN/replies.cases"  > "$GOLDEN/replies.golden"
"$OUT/amcp_oracle" decoding "$GOLDEN/decoding.cases" > "$GOLDEN/decoding.golden"

# Record which original the golden files came from.
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden files regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"

# NDI SDK layout (crates/caspar-ndi): plain C++ against the vendored SDK headers.
g++ -std=c++17 -w -I"$SRC/lib/ndi/include" -o "$OUT/ndi_layout_oracle" "$HERE/ndi_layout_oracle.cpp"
NDI_GOLDEN="$ROOT/crates/caspar-ndi/tests/golden"
"$OUT/ndi_layout_oracle" > "$NDI_GOLDEN/ndi_layout.golden"
cp "$GOLDEN/ORIGINAL_COMMIT" "$NDI_GOLDEN/ORIGINAL_COMMIT"

# Every oracle in its own folder: oracle/<name>/build.sh <client checkout>.
# tools/ci/run-oracles.sh sets ORACLE_ROOT_ONLY=1 and runs each one itself, so
# that one failing oracle does not stop the rest.
[ -n "${ORACLE_ROOT_ONLY:-}" ] && exit 0
for script in "$HERE"/*/build.sh; do
    [ -x "$script" ] || continue
    echo "running $script"
    "$script" "$CLIENT"
done
