#!/usr/bin/env bash
# Oracle for caspar-panel-rundown's open_from_url module (work item 58).
#
#   oracle/open_from_url/build.sh /path/to/casparcg-client
#
# Compiles the original src/Widgets/Rundown/OpenRundownFromUrlDialog.cpp
# unmodified (DatabaseManager is the stub in stub/, which only answers the
# RundownRepository setting) against Qt 6, runs it offscreen against a local
# HTTP server for every case in
# crates/caspar-panel-rundown/tests/open_from_url/corpus.txt and writes
# golden.txt next to it. Needs qt6-base-dev, qt6-base-dev-tools (uic) and
# qt6-5compat-dev.
set -euo pipefail
CLIENT="${1:?usage: oracle/open_from_url/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
DATA="$ROOT/crates/caspar-panel-rundown/tests/open_from_url"
mkdir -p "$OUT"
LIBEXEC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)"
[ -x "$LIBEXEC/moc" ] || LIBEXEC=/usr/lib/qt6/libexec

DIALOG="$SRC/Widgets/Rundown/OpenRundownFromUrlDialog"
"$LIBEXEC/uic" "$DIALOG.ui" -o "$OUT/ui_OpenRundownFromUrlDialog.h"
"$LIBEXEC/moc" -I"$OUT" -I"$HERE/stub" -I"$SRC/Widgets" "$DIALOG.h" -o "$OUT/moc_OpenRundownFromUrlDialog.cpp"
g++ -std=c++17 -fPIC -O1 -w -DWIDGETS_LIBRARY \
    -I"$HERE/stub" -I"$OUT" -I"$SRC/Widgets/Rundown" -I"$SRC/Widgets" \
    "$HERE/oracle.cpp" "$DIALOG.cpp" "$OUT/moc_OpenRundownFromUrlDialog.cpp" \
    -o "$OUT/open_from_url_oracle" \
    $(pkg-config --cflags --libs Qt6Widgets Qt6Network Qt6Core5Compat)
LANG=C.UTF-8 QT_QPA_PLATFORM=offscreen QT_LOGGING_RULES='*.debug=false;*.warning=false' \
    "$OUT/open_from_url_oracle" "$DATA/corpus.txt" > "$DATA/golden.txt"
git -C "$CLIENT" rev-parse HEAD > "$DATA/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$DATA/ORIGINAL_COMMIT"
echo "open_from_url golden regenerated: $(grep -c '^case ' "$DATA/golden.txt") cases"
