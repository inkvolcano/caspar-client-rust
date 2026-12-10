#!/usr/bin/env bash
# Build the shortcuts oracle from a checkout of the original C++ client and
# regenerate crates/caspar-ui/tests/golden/shortcuts/*.golden.
#
#   oracle/shortcuts/build.sh /path/to/casparcg-client
#
# Needs Qt 6 widgets development files (Debian/Ubuntu: qt6-base-dev) and
# xvfb-run. Runs on the offscreen platform (Windows' keyboard scheme) and on
# xcb under Xvfb (the X11 scheme).
set -euo pipefail

CLIENT="${1:?usage: oracle/shortcuts/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" \
    $(pkg-config --cflags Qt6Widgets) \
    -o "$OUT/shortcuts_oracle" "$HERE/shortcuts_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets)

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/map_oracle" "$HERE/map_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

GOLDEN="$ROOT/crates/caspar-ui/tests/golden/shortcuts"
for mode in keyseq override release; do
    "$OUT/shortcuts_oracle" "$mode" < "$GOLDEN/$mode.cases" > "$GOLDEN/$mode.golden"
done
# The X11 keyboard scheme a Linux desktop gets (xcb), from the same cases.
QT_QPA_PLATFORM=xcb xvfb-run -a "$OUT/shortcuts_oracle" override \
    < "$GOLDEN/override.cases" 2>/dev/null | grep -v '^QStandardPaths' > "$GOLDEN/override-x11.golden"
"$OUT/map_oracle" < "$GOLDEN/map.cases" > "$GOLDEN/map.golden"
"$OUT/shortcuts_oracle" names < /dev/null > "$GOLDEN/names.golden"

# How Qt names the modifiers on this OS. Only Linux's file is written here;
# platform-macos.golden comes from the same program on a Mac (the
# shortcuts-oracle workflow builds and diffs both).
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Gui) \
    -o "$OUT/platform_oracle" "$HERE/platform_oracle.cpp" $(pkg-config --libs Qt6Gui)
if [ "$(uname -s)" = Linux ]; then
    "$OUT/platform_oracle" > "$GOLDEN/platform-linux.golden"
fi

# The original's own test, unchanged.
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) \
    -o "$OUT/test-hotkeyrelease" "$CLIENT/tools/test-hotkeyrelease.cpp" $(pkg-config --libs Qt6Core)
"$OUT/test-hotkeyrelease"

git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$GOLDEN/ORIGINAL_COMMIT"
echo "golden files regenerated from $(cat "$GOLDEN/ORIGINAL_COMMIT")"
