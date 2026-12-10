#!/usr/bin/env bash
# Build the Settings tooltip oracle (work item 402) against the original
# client and regenerate caspar-ui's settings_tooltips.golden.
#
#   oracle/tooltips/build.sh /path/to/casparcg-client
#
# Needs what the full C++ client needs on Linux (qt6-base-dev, qt6-5compat-dev,
# libqt6sql6-sqlite, qt6-multimedia-dev, qt6-websockets-dev, libvlc-dev,
# libboost-all-dev, cmake) and the oscpack submodule. Builds the client's
# libraries in <client>/build-oracle (about ten minutes the first time), then
# links the oracle against the unchanged SettingsDialog in them and runs it
# offscreen in an empty HOME. Shares the build with oracle/settings_window.
# oracle/tooltips/qt_tooltips.cpp (Qt only) pins the Qt tooltip facts
# caspar_common::tool_tip is built on.
set -euo pipefail

CLIENT="$(cd "${1:?usage: oracle/tooltips/build.sh /path/to/casparcg-client}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build"
BUILD="$CLIENT/build-oracle"
JOBS="${JOBS:-$(nproc)}"
mkdir -p "$OUT" "$BUILD"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1)"
cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release -DLIBVLCCORE_LIBRARY="$VLCCORE" > "$OUT/settings_tooltips_cmake.log"
make -C "$BUILD" -j"$JOBS" widgets core_resources_1 widgets_resources_1 widgets_resources_2 widgets_resources_3 > "$OUT/settings_tooltips_make.log" 2>&1

FLAGS="$BUILD/Widgets/CMakeFiles/widgets.dir/flags.make"
DEFINES="$(sed -n 's/^CXX_DEFINES = //p' "$FLAGS")"
INCLUDES="$(sed -n 's/^CXX_INCLUDES = //p' "$FLAGS")"
RESOURCES="$(find "$BUILD/" -path '*_resources_*.dir/.rcc/*.o')"

# shellcheck disable=SC2086
g++ -std=c++17 -O1 -fPIC -w $DEFINES $INCLUDES \
    -o "$OUT/settings_tooltips" "$HERE/settings_tooltips.cpp" $RESOURCES \
    -Wl,--start-group \
    "$BUILD"/Widgets/libwidgets.a "$BUILD"/Core/libcore.a "$BUILD"/Caspar/libcaspar.a "$BUILD"/Common/libcommon.a \
    "$BUILD"/Gpi/libgpi.a "$BUILD"/Ndi/libndi.a "$BUILD"/Osc/libosc.a "$BUILD"/Repository/librepository.a "$BUILD"/Web/libweb.a \
    -Wl,--end-group \
    $(pkg-config --libs Qt6Widgets Qt6Sql Qt6Network Qt6Multimedia Qt6WebSockets Qt6Core5Compat) \
    -lboost_thread -lboost_chrono -lboost_atomic -lboost_system -lvlc "$VLCCORE" -lpthread -ldl

HOME_DIR="$(mktemp -d)"
trap 'rm -rf "$HOME_DIR"' EXIT
GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
HOME="$HOME_DIR" QT_QPA_PLATFORM=offscreen "$OUT/settings_tooltips" > "$GOLDEN/settings_tooltips.golden" 2> "$OUT/settings_tooltips.log"
(cd "$CLIENT" && git rev-parse HEAD) > "$GOLDEN/settings_tooltips.ORIGINAL_COMMIT"
echo "$(grep -vc '^#' "$GOLDEN/settings_tooltips.golden") widgets written to $GOLDEN/settings_tooltips.golden"

# The Qt facts (no client code): disabled widgets, parents, transparent
# widgets, menus, placement, look.
g++ -std=c++17 -fPIC -o "$OUT/qt_tooltips" "$HERE/qt_tooltips.cpp" $(pkg-config --cflags --libs Qt6Widgets Qt6Test)
QT_QPA_PLATFORM=offscreen "$OUT/qt_tooltips" "$CLIENT/src/Widgets/Stylesheets" > "$ROOT/crates/caspar-common/tests/golden/qt_tooltips.golden" 2> "$OUT/qt_tooltips.log"
