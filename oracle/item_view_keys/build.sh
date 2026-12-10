#!/usr/bin/env bash
# Build the item view keys oracle and regenerate
# crates/caspar-common/tests/golden/item_view/keys.golden (work item 395).
#
#   oracle/item_view_keys/build.sh [/path/to/casparcg-client]
#
# Needs Qt 6 widgets and test development files (Debian/Ubuntu:
# qt6-base-dev). Runs on the offscreen platform with the Fusion style, the
# style the client gets on Linux; Windows' style answers the two style hints
# the views read the same way. The client checkout is only used to record
# its commit: the lists are rebuilt here as the client sets them up (README).
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/item_view_oracle" "$HERE/item_view_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-common/tests/golden/item_view"
mkdir -p "$GOLDEN"
"$OUT/item_view_oracle" "${CASES:-240}" "${STEPS:-40}" "${SEED:-395}" > "$GOLDEN/keys.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/QT_VERSION"
if [ -n "$CLIENT" ]; then
    git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
fi
echo "wrote $GOLDEN/keys.golden ($(grep -c '^state' "$GOLDEN/keys.golden") states)"
