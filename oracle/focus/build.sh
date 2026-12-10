#!/bin/sh
# Builds oracle/focus/build/focus_oracle (item 283). Needs qt6-base-dev.
# Run: xvfb-run -a oracle/focus/build/focus_oracle > crates/caspar-ui/tests/golden/focus.golden
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$here/build"
c++ -std=c++17 -fPIC -O1 "$here/focus_oracle.cpp" -o "$here/build/focus_oracle" \
    $(pkg-config --cflags --libs Qt6Widgets Qt6Test Qt6Gui Qt6Core)
echo "$here/build/focus_oracle"
