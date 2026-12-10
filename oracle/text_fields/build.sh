#!/usr/bin/env bash
# Build the text field oracle and regenerate
# crates/qtcompat/tests/golden/text_fields/{windows,x11}.golden: what real
# QLineEdit, QPlainTextEdit and QTextEdit widgets do on cases.txt, under Qt's
# Windows key scheme (the offscreen platform) and X11's (xcb under Xvfb).
#
#   oracle/text_fields/build.sh
#
# Needs Qt 6 widgets and test development files (Debian/Ubuntu: qt6-base-dev)
# and xvfb-run. Qt itself is the oracle: the C++ client's fields are plain
# QLineEdit/QPlainTextEdit widgets, so no client checkout is needed.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/qtcompat/tests/golden/text_fields"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/text_fields_oracle" "$HERE/text_fields_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
chmod 700 "$XDG_RUNTIME_DIR"
QT_QPA_PLATFORM=offscreen "$OUT/text_fields_oracle" < "$GOLDEN/cases.txt" 2>/dev/null > "$GOLDEN/windows.golden"
QT_QPA_PLATFORM=xcb xvfb-run -a "$OUT/text_fields_oracle" < "$GOLDEN/cases.txt" 2>/dev/null > "$GOLDEN/x11.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/QT_VERSION"
echo "text field goldens regenerated with Qt $(cat "$GOLDEN/QT_VERSION")"
