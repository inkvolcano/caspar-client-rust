#!/usr/bin/env bash
# Writes crates/caspar-ui/tests/golden/emoji_fonts/qt.txt: which emoji in
# labels.txt Qt draws in colour, and in how many glyphs, with a Linux
# desktop's fonts (fonts.conf: DejaVu Sans and Noto Color Emoji under the
# system's fontconfig rules). crates/caspar-ui/tests/emoji_fonts.rs draws the
# same labels in the client and compares. Needs Qt 6 (qt6-base-dev), cmake,
# ninja, fonts-dejavu-core and fonts-noto-color-emoji; no C++ client checkout
# (this is Qt's own font fallback).
#
#   oracle/emoji_fonts/build.sh
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$HERE/../.."
BUILD="${BUILD:-$ROOT/target/oracle/emoji_fonts}"
cmake -S "$HERE" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$BUILD" > /dev/null
OUT="$ROOT/crates/caspar-ui/tests/golden/emoji_fonts"
mkdir -p "$OUT"
FONTCONFIG_FILE="$HERE/fonts.conf" QT_QPA_PLATFORM=offscreen \
    "$BUILD/emoji_fonts_oracle" "$ROOT/crates/caspar-ui/assets/fonts" "$HERE/labels.txt" \
    > "$OUT/qt.txt"
pkg-config --modversion Qt6Core > "$OUT/QT_VERSION"
echo "$OUT/qt.txt"
# Which font Qt draws each symbol from, with several fallback fonts
# (symbols.conf; also needs fonts-inter, fonts-freefont-ttf, fonts-unifont):
# crates/caspar-ui/tests/fallback_fonts.rs.
FONTCONFIG_FILE="$HERE/symbols.conf" QT_QPA_PLATFORM=offscreen \
    "$BUILD/emoji_fonts_oracle" "$ROOT/crates/caspar-ui/assets/fonts" "$HERE/symbols.txt" families \
    > "$OUT/qt_families.txt"
echo "$OUT/qt_families.txt"
