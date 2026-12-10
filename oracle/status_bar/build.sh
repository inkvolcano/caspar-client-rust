#!/bin/sh
# Builds the status bar oracle against Qt 6 and rewrites
# crates/caspar-panel-status/tests/golden/status_bar_text.txt: what the status
# bar's rich-text label shows for each message in cases.txt.
#
#   oracle/status_bar/build.sh
#
# Needs qt6-base-dev; runs offscreen.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/status_bar"
golden="$root/crates/caspar-panel-status/tests/golden"
mkdir -p "$build" "$golden"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Gui) \
    "$here/status_bar_oracle.cpp" $(pkg-config --libs Qt6Gui) -o "$build/status_bar_oracle"
QT_QPA_PLATFORM=offscreen "$build/status_bar_oracle" "$here/cases.txt" > "$golden/status_bar_text.txt" 2>/dev/null
pkg-config --modversion Qt6Core > "$golden/status_bar_text.QT_VERSION"
echo "wrote crates/caspar-panel-status/tests/golden/status_bar_text.txt"
