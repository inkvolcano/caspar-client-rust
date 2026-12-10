#!/usr/bin/env bash
# Build the drag look oracle and regenerate
# crates/caspar-common/tests/golden/drag_autoscroll.golden from
# drag_autoscroll.cases.
#
#   oracle/drag_look/build.sh [/path/to/casparcg-client]
#
# The tree is set up as the C++ client's RundownTreeWidget.ui and
# RundownTreeBaseWidget set theirs up (see autoscroll_oracle.cpp); the checkout
# is only used to record the commit that was read. Needs qt6-base-dev; runs
# offscreen.
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets) \
    -o "$OUT/autoscroll_oracle" "$HERE/autoscroll_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets)

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
QT_QPA_PLATFORM=offscreen XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}" \
    "$OUT/autoscroll_oracle" < "$GOLDEN/drag_autoscroll.cases" > "$GOLDEN/drag_autoscroll.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/drag_autoscroll.QT_VERSION"
if [ -n "$CLIENT" ]; then
    COMMIT=$(git -C "$CLIENT" rev-parse HEAD 2>/dev/null) || COMMIT=unknown
    echo "$COMMIT" > "$GOLDEN/drag_autoscroll.ORIGINAL_COMMIT"
fi
echo "drag_autoscroll.golden: $(wc -l < "$GOLDEN/drag_autoscroll.golden") lines"
