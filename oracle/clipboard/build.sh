#!/bin/sh
# Builds oracle/clipboard/build/qt_clipboard (item 281). Needs qt6-base-dev.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$here/build"
c++ -std=c++17 -fPIC -O1 "$here/qt_clipboard.cpp" -o "$here/build/qt_clipboard" \
    $(pkg-config --cflags --libs Qt6Gui Qt6Core)
echo "$here/build/qt_clipboard"
