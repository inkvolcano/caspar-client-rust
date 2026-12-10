#!/usr/bin/env bash
# Build push_oracle from a checkout of the original C++ client and regenerate
# the caspar-push golden files.
#
#   oracle/push/build.sh /path/to/casparcg-client
#
# Needs Qt 6 development headers and moc (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/push/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

FLAGS=(-std=c++17 -fPIC -O1 -w
       -I"$SRC" -I"$SRC/Push" -I"$SRC/Common"
       -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtNetwork" -I"$QTINC/QtWidgets")

"$MOC" "$SRC/Push/PushWindow.h" -o "$OUT/moc_PushWindow.cpp"
"$MOC" "$SRC/Push/AssignmentsDialog.h" -o "$OUT/moc_AssignmentsDialog.cpp"

g++ "${FLAGS[@]}" -o "$OUT/push_oracle" \
    "$HERE/push_oracle.cpp" \
    "$SRC/Push/PushWindow.cpp" "$SRC/Push/AssignmentsDialog.cpp" \
    "$OUT/moc_PushWindow.cpp" "$OUT/moc_AssignmentsDialog.cpp" \
    -lQt6Core -lQt6Gui -lQt6Network -lQt6Widgets

GOLDEN="$ROOT/crates/caspar-push/tests/golden"
"$OUT/push_oracle" "$GOLDEN/push.cases" > "$GOLDEN/push.golden"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden files regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
