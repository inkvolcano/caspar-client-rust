#!/usr/bin/env bash
# Build the mnemonics oracle and regenerate
# crates/caspar-common/tests/golden/mnemonics.golden from mnemonics.cases.
#
#   oracle/mnemonics/build.sh [/path/to/casparcg-client]
#
# The cases are the C++ client's & mnemonics (docs/parity/mnemonics.md) plus
# the Qt rules around them (clashes, buddies, menus, tabs, the menu bar). The
# checkout is only used to record the commit. Needs qt6-base-dev and
# qt6-base-private-dev is not needed; runs offscreen.
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/mnemonics_oracle" "$HERE/mnemonics_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
QT_QPA_PLATFORM=offscreen "$OUT/mnemonics_oracle" < "$GOLDEN/mnemonics.cases" > "$GOLDEN/mnemonics.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/mnemonics.QT_VERSION"
if [ -n "$CLIENT" ]; then
    git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/mnemonics.ORIGINAL_COMMIT" 2>/dev/null || true
fi
echo "mnemonics.golden: $(wc -l < "$GOLDEN/mnemonics.golden") lines"
