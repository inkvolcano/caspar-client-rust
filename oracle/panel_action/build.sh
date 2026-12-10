#!/usr/bin/env bash
# Build the Action panel oracle from a checkout of the original C++ client and
# regenerate crates/caspar-panel-action/tests/golden/.
#
#   oracle/panel_action/build.sh /path/to/casparcg-client
#
# Needs qt6-base-dev and qt6-base-dev-tools (uic). Runs on Qt's offscreen
# platform, so no display is needed.
set -euo pipefail

CLIENT="${1:?usage: oracle/panel_action/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-panel-action/tests/golden"
mkdir -p "$OUT" "$GOLDEN"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
UIC="$(command -v uic || echo /usr/lib/qt6/libexec/uic)"
[ -x "$UIC" ] || UIC=/usr/lib/qt6/bin/uic

"$UIC" "$SRC/Widgets/Action/ActionWidget.ui" -o "$OUT/ui_ActionWidget.h"
g++ -std=c++17 -fPIC -O1 -w -I"$OUT" \
    -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets" \
    -o "$OUT/action_oracle" "$HERE/action_oracle.cpp" \
    -lQt6Widgets -lQt6Gui -lQt6Core

export QT_QPA_PLATFORM=offscreen
for theme in Curve Flat Light; do
    "$OUT/action_oracle" "$SRC" "$theme" > "$GOLDEN/$theme.golden"
done
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
