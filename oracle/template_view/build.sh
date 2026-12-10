#!/usr/bin/env bash
# Build the Qt WebEngine side of the template preview parity check (item 222)
# from a checkout of the original C++ client.
#
#   oracle/template_view/build.sh /path/to/casparcg-client
#
# Needs qt6-webengine-dev. Refuses to build when PreviewWidget's template
# functions no longer match the copies in template_view.cpp (mirror.py).
set -euo pipefail

CLIENT="${1:?usage: oracle/template_view/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/../build"
mkdir -p "$OUT"

python3 "$HERE/mirror.py" "$SRC/Widgets/PreviewWidget.cpp"

g++ -std=c++17 -fPIC -O1 -w -I"$SRC/Common" \
    $(pkg-config --cflags Qt6WebEngineWidgets Qt6Widgets) \
    -o "$OUT/template_view" "$HERE/template_view.cpp" \
    $(pkg-config --libs Qt6WebEngineWidgets Qt6WebEngineCore Qt6Widgets Qt6Core)
git -C "$CLIENT" rev-parse HEAD > "$OUT/template_view.commit"
