#!/usr/bin/env bash
# Build the scroll-to oracle (work item 424) and regenerate
# crates/caspar-common/tests/golden/scroll_to.golden.
#
#   oracle/scroll_to/build.sh [/path/to/casparcg-client]
#
# The cases are plain Qt 6.4 views set up as the C++ client sets up its own
# (see the comment at the top of scroll_to_oracle.cpp), so the client checkout
# is only used to record which commit the rules were read from. Needs
# qt6-base-dev; runs on the offscreen platform (about 20 s, most of it the
# press cases waiting for Qt's delayed scroll).
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/scroll_to_oracle" "$HERE/scroll_to_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
QT_QPA_PLATFORM=offscreen "$OUT/scroll_to_oracle" > "$GOLDEN/scroll_to.golden"
if [ -n "$CLIENT" ]; then
    git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/scroll_to.ORIGINAL_COMMIT"
fi
pkg-config --modversion Qt6Widgets > "$GOLDEN/scroll_to.QT_VERSION"
echo "scroll_to.golden: $(wc -l < "$GOLDEN/scroll_to.golden") lines"
