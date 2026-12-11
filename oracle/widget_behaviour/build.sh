#!/bin/sh
# Oracle for combo, check and spin box behaviour (item 397): real Qt widgets
# under the keys, wheel and mouse, in the Windows and Fusion styles. Writes
# crates/caspar-widgets/tests/golden/behaviour.txt, which
# crates/caspar-widgets/tests/behaviour.rs replays. Needs g++, pkg-config,
# qt6-base-dev, qt6-base-private-dev (QWindowSystemInterface, for real wheel
# events) and the C++ client checkout (for WheelGuard.h) at
# ../../../inkvolcano/casparcg-client, or CLIENT=<checkout>.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
client=${CLIENT:-${1:-$root/../inkvolcano/casparcg-client}}
build="$here/build"
mkdir -p "$build" "$root/crates/caspar-widgets/tests/golden"
g++ -std=c++17 -fPIC -O1 -w -include "$client/src/Widgets/WheelGuard.h" \
    $(pkg-config --cflags Qt6Widgets Qt6Test) -I"$(pkg-config --variable=includedir Qt6Gui)/QtGui/$(pkg-config --modversion Qt6Gui)" -DWHEELGUARD_INCLUDED \
    "$here/behaviour_oracle.cpp" $(pkg-config --libs Qt6Widgets Qt6Test) -o "$build/behaviour_oracle"
css="$client/src/Widgets/Stylesheets/Flat"
CSS_WINDOWS=$(cat "$css/Default.css" "$css/Extended.css" "$css/Windows.css") \
CSS_LINUX=$(cat "$css/Default.css" "$css/Extended.css" "$css/Linux.css") \
QT_QPA_PLATFORM=offscreen "$build/behaviour_oracle" "$here/cases.txt" \
    > "$root/crates/caspar-widgets/tests/golden/behaviour.txt"
echo "wrote crates/caspar-widgets/tests/golden/behaviour.txt"
