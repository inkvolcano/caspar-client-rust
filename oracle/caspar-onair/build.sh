#!/usr/bin/env bash
# Build the timer oracle from a checkout of the original C++ client and
# regenerate the golden file caspar-onair's tests compare against.
#
#   oracle/caspar-onair/build.sh /path/to/casparcg-client
#
# It compiles the client's own Widgets/Utils/ItemScheduler.cpp and
# AutoLoopController.cpp, with DatabaseManager and EventManager replaced by
# the two small headers in stubs/, and runs them on real QTimers. The run
# takes about 25 seconds, because the timers are real.
#
# Needs Qt 6 development headers and moc (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/caspar-onair/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

"$MOC" "$SRC/Widgets/Utils/ItemScheduler.h" -o "$OUT/moc_ItemScheduler.cpp"
"$MOC" "$SRC/Widgets/Utils/AutoLoopController.h" -o "$OUT/moc_AutoLoopController.cpp"

# stubs/ comes first, so the originals' #include "DatabaseManager.h" and
# "EventManager.h" find the stand-ins.
g++ -std=c++17 -fPIC -O1 -w \
    -DCOMMON_LIBRARY -DCORE_LIBRARY -DWIDGETS_LIBRARY \
    -I"$HERE/stubs" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC/Widgets" -I"$SRC/Widgets/Utils" \
    -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/timer_oracle" \
    "$HERE/timer_oracle.cpp" \
    "$SRC/Widgets/Utils/ItemScheduler.cpp" "$SRC/Widgets/Utils/AutoLoopController.cpp" \
    "$SRC/Core/Events/Rundown/AutoLoopCountdownEvent.cpp" \
    "$OUT/moc_ItemScheduler.cpp" "$OUT/moc_AutoLoopController.cpp" \
    -lQt6Core

GOLDEN="$ROOT/crates/caspar-onair/tests/golden"
"$OUT/timer_oracle" "$GOLDEN/timers.cases" > "$GOLDEN/timers.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden file regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
