#!/usr/bin/env bash
# Regenerate the list of type names the original RundownItemFactory makes a
# row for, in the order it tests them, for caspar-commands' item_factory test.
#
#   oracle/item_factory/build.sh /path/to/casparcg-client
#
# The Rundown:: constants the factory compares against are taken from its
# source in order and printed by a program compiled against the original
# Common/Global.h, so the golden file holds their real values.
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/item_factory/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

{
    echo '#include "Global.h"'
    echo '#include <cstdio>'
    echo 'int main() {'
    grep -o 'model\.getType() == Rundown::[A-Z_]*' "$SRC/Widgets/Rundown/RundownItemFactory.cpp" \
        | sed 's/.*Rundown::\([A-Z_]*\)/    std::printf("%s\\n", qPrintable(Rundown::\1));/'
    echo '    return 0;'
    echo '}'
} > "$OUT/item_factory_oracle.cpp"

g++ -std=c++17 -fPIC -O0 -w -DCOMMON_LIBRARY \
    -I"$SRC/Common" -I"$SRC" -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" \
    -o "$OUT/item_factory_oracle" "$OUT/item_factory_oracle.cpp" -lQt6Gui -lQt6Core

GOLDEN="$ROOT/crates/caspar-commands/tests/golden"
"$OUT/item_factory_oracle" > "$GOLDEN/item_factory.types"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/item_factory.ORIGINAL_COMMIT" 2>/dev/null \
    || echo unknown > "$GOLDEN/item_factory.ORIGINAL_COMMIT"
echo "golden file regenerated from $(cat "$GOLDEN/item_factory.ORIGINAL_COMMIT")"
