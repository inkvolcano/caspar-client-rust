#!/usr/bin/env bash
# The rundown view's formatting and colours, from the original's own code.
#
#   oracle/panel_rundown/build.sh /path/to/casparcg-client
#
# Compiles RundownWidgetHelper's formatting functions (cut out of the header
# unmodified: the header itself pulls in the database and event managers),
# Global.h's ChannelColor and ColorCache, Common/Timecode and
# Core/Animations/ActiveAnimation against Qt 6, and writes
# crates/caspar-panel-rundown/tests/golden/view.golden.
# Needs qt6-base-dev.
set -euo pipefail

CLIENT="${1:?usage: oracle/panel_rundown/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC=/usr/lib/qt6/libexec/moc
[ -x "$MOC" ] || MOC="$(pkg-config --variable=libexecdir Qt6Core)/moc"

# Each helper function, from its signature to the closing brace at its
# indentation, exactly as the original has it.
HELPER="$SRC/Widgets/Rundown/RundownWidgetHelper.h"
: > "$OUT/helper_functions.inc"
for fn in badgeText channelColor activeColor formatTimecode humanReadableDuration \
          formatSeconds formatDelay formatDuration timecodeToSeconds; do
    awk -v fn="$fn" '
        !inside && $0 ~ ("^    inline [A-Za-z:]+[&]? " fn "\\(") { inside = 1 }
        inside { print }
        inside && /^    }$/ { inside = 0; exit }
    ' "$HELPER" >> "$OUT/helper_functions.inc"
done
grep -q timecodeToSeconds "$OUT/helper_functions.inc"

"$MOC" "$SRC/Core/Animations/ActiveAnimation.h" -o "$OUT/moc_ActiveAnimation.cpp"

g++ -std=c++17 -fPIC -O1 -w -DCORE_LIBRARY -DCOMMON_LIBRARY \
    -I"$OUT" -I"$SRC/Common" -I"$SRC/Core" -I"$SRC/Core/Animations" -I"$SRC" \
    -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets" \
    -o "$OUT/panel_rundown_oracle" \
    "$HERE/panel_rundown_oracle.cpp" "$SRC/Common/Timecode.cpp" \
    "$SRC/Core/Animations/ActiveAnimation.cpp" "$OUT/moc_ActiveAnimation.cpp" \
    -lQt6Widgets -lQt6Gui -lQt6Core

GOLDEN="$ROOT/crates/caspar-panel-rundown/tests/golden"
mkdir -p "$GOLDEN"
QT_QPA_PLATFORM=offscreen "$OUT/panel_rundown_oracle" > "$GOLDEN/view.golden"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "view.golden regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
