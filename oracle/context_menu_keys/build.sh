#!/usr/bin/env bash
# Qt 6.4 probe for context menus opened from the keyboard (item 423): where
# the Menu key puts the menu of a tree, tab bar, line edit, spin box and
# plain text edit, which entries the standard text menus have, and what
# Down/Up/Esc/letters do in the open menu. Compares with expected.txt.
#
#   oracle/context_menu_keys/build.sh
#
# Needs qt6-base-dev and qt6-base-private-dev. Runs offscreen.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"
g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets) -I"$(pkg-config --variable=includedir Qt6Gui)/QtGui/$(pkg-config --modversion Qt6Gui)" \
    -I"$(pkg-config --variable=includedir Qt6Gui)/QtGui/$(pkg-config --modversion Qt6Gui)/QtGui" \
    -I"$(pkg-config --variable=includedir Qt6Core)/QtCore/$(pkg-config --modversion Qt6Core)" \
    -o "$OUT/context_menu_keys" "$HERE/context_menu_keys.cpp" \
    $(pkg-config --libs Qt6Widgets)
QT_QPA_PLATFORM=offscreen "$OUT/context_menu_keys" 2>&1 \
    | grep -v -E "QStandardPaths|This plugin" > "$OUT/out.txt"
diff -u "$HERE/expected.txt" "$OUT/out.txt"
echo "context_menu_keys oracle matches"
