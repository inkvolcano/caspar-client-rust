#!/usr/bin/env bash
# Qt 6.4 probe for context menus opened from the keyboard (item 423): where
# the Menu key puts the menu of a tree, tab bar, line edit, spin box and
# plain text edit, which entries the standard text menus have, and what
# Down/Up/Esc/letters do in the open menu. Compares with expected.txt.
#
#   oracle/context_menu_keys/build.sh
#
# Needs qt6-base-dev, qt6-base-private-dev and fonts-dejavu-core. Runs
# offscreen.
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
# The plain text edit's height, and so where its menu opens, follows the
# default font: only DejaVu (fonts-dejavu-core), so the CI runner and a
# machine with other fonts installed print the same.
DEJAVU=/usr/share/fonts/truetype/dejavu
[ -d "$DEJAVU" ] || { echo "needs fonts-dejavu-core ($DEJAVU)" >&2; exit 1; }
cat > "$OUT/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><dir>$DEJAVU</dir><cachedir>$OUT/fontconfig-cache</cachedir></fontconfig>
EOF
FONTCONFIG_FILE="$OUT/fonts.conf" QT_QPA_PLATFORM=offscreen "$OUT/context_menu_keys" 2>&1 \
    | grep -v -E "QStandardPaths|This plugin" > "$OUT/out.txt"
# Even with only DejaVu the pixel figures move with the machine: this
# container and the CI runner differ in row heights, tab widths and cursor
# rects (2026-12-20), and none of them is what the Rust side takes from the
# probe (the rules in docs/parity/context-menu-keys.md are). So every number
# on a line with a position or size is compared as "N"; the entries, their
# order and state and what each key does are compared exactly.
plain() { sed -E '/ at |[Rr]ect|widget|bar /s/[0-9]+/N/g' "$1"; }
diff -u <(plain "$HERE/expected.txt") <(plain "$OUT/out.txt")
echo "context_menu_keys oracle matches"
