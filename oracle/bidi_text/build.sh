#!/usr/bin/env bash
# Writes crates/caspar-ui/tests/golden/bidi_text/qt.txt: Qt's layout of the
# right-to-left, mixed-direction and emoji cases in cases.txt, and how a
# QLineEdit moves and deletes through them. crates/caspar-ui/tests/bidi_text.rs
# compares the client's text layout with it. Needs Qt 6 (qt6-base-dev), cmake
# and ninja; no C++ client checkout (this is Qt's own text engine).
#
#   oracle/bidi_text/build.sh
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$HERE/../.."
BUILD="${BUILD:-$ROOT/target/oracle/bidi_text}"
cmake -S "$HERE" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$BUILD" > /dev/null
OUT="$ROOT/crates/caspar-ui/tests/golden/bidi_text"
mkdir -p "$OUT"
FONTCONFIG_FILE="$HERE/fonts.conf" QT_QPA_PLATFORM=offscreen \
    "$BUILD/bidi_text_oracle" "$ROOT/crates/caspar-ui/assets/fonts" "$HERE/cases.txt" \
    > "$OUT/qt.txt"
pkg-config --modversion Qt6Core > "$OUT/QT_VERSION"
echo "$OUT/qt.txt"
