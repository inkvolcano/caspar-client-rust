#!/usr/bin/env bash
# Build the dialogs oracle and regenerate
# crates/caspar-common/tests/golden/dialogs.golden from dialogs.cases.
#
#   oracle/dialogs/build.sh [/path/to/casparcg-client]
#
# The cases are the C++ client's QMessageBox and QDialogButtonBox set-ups
# (see docs/parity/message-boxes.md); the checkout is only used to record the
# commit they were read from. Needs qt6-base-dev; runs offscreen.
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/dialogs_oracle" "$HERE/dialogs_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
QT_QPA_PLATFORM=offscreen "$OUT/dialogs_oracle" < "$GOLDEN/dialogs.cases" > "$GOLDEN/dialogs.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/dialogs.QT_VERSION"
if [ -n "$CLIENT" ]; then
    git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/dialogs.ORIGINAL_COMMIT" 2>/dev/null || true
fi
echo "dialogs.golden: $(wc -l < "$GOLDEN/dialogs.golden") lines"
