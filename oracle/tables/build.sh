#!/usr/bin/env bash
# Build the tables oracle against the original client and regenerate
# crates/caspar-common/tests/golden/tables.golden from oracle/tables/cases.txt.
#
#   oracle/tables/build.sh /path/to/casparcg-client
#
# Needs what the full C++ client needs on Linux (qt6-base-dev, qt6-5compat-dev,
# libqt6sql6-sqlite, qt6-multimedia-dev, qt6-websockets-dev, libvlc-dev,
# libboost-all-dev, cmake) and the oscpack submodule. Builds the client's
# libraries in <client>/build-oracle (shared with oracle/settings_window; about
# ten minutes the first time), links the oracle against the unchanged
# SettingsDialog and InspectorTemplateWidget in them and runs it offscreen in
# an empty HOME.
set -euo pipefail

CLIENT="$(cd "${1:?usage: oracle/tables/build.sh /path/to/casparcg-client}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build"
BUILD="$CLIENT/build-oracle"
JOBS="${JOBS:-$(nproc)}"
mkdir -p "$OUT" "$BUILD"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1)"
cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release -DLIBVLCCORE_LIBRARY="$VLCCORE" > "$OUT/tables_cmake.log"
make -C "$BUILD" -j"$JOBS" widgets core_resources_1 widgets_resources_1 widgets_resources_2 widgets_resources_3 > "$OUT/tables_make.log" 2>&1

FLAGS="$BUILD/Widgets/CMakeFiles/widgets.dir/flags.make"
DEFINES="$(sed -n 's/^CXX_DEFINES = //p' "$FLAGS")"
INCLUDES="$(sed -n 's/^CXX_INCLUDES = //p' "$FLAGS")"
RESOURCES="$(find "$BUILD/" -path '*_resources_*.dir/.rcc/*.o')"

# shellcheck disable=SC2086
g++ -std=c++17 -O1 -fPIC -w $DEFINES $INCLUDES $(pkg-config --cflags Qt6Test) \
    -o "$OUT/tables_oracle" "$HERE/tables_oracle.cpp" $RESOURCES \
    -Wl,--start-group \
    "$BUILD"/Widgets/libwidgets.a "$BUILD"/Core/libcore.a "$BUILD"/Caspar/libcaspar.a "$BUILD"/Common/libcommon.a \
    "$BUILD"/Gpi/libgpi.a "$BUILD"/Ndi/libndi.a "$BUILD"/Osc/libosc.a "$BUILD"/Repository/librepository.a "$BUILD"/Web/libweb.a \
    -Wl,--end-group \
    $(pkg-config --libs Qt6Widgets Qt6Sql Qt6Network Qt6Multimedia Qt6WebSockets Qt6Core5Compat Qt6Test) \
    -lboost_thread -lboost_chrono -lboost_atomic -lboost_system -lvlc "$VLCCORE" -lpthread -ldl

HOME_DIR="$(mktemp -d)"
trap 'rm -rf "$HOME_DIR"' EXIT
GOLDEN="$ROOT/crates/caspar-common/tests/golden"
HOME="$HOME_DIR" QT_QPA_PLATFORM=offscreen "$OUT/tables_oracle" "$HERE/cases.txt" > "$GOLDEN/tables.golden" 2> "$OUT/tables.log"
(cd "$CLIENT" && git rev-parse HEAD) > "$GOLDEN/tables.ORIGINAL_COMMIT"
pkg-config --modversion Qt6Widgets > "$GOLDEN/tables.QT_VERSION"
echo "tables.golden: $(grep -c ' -> ' "$GOLDEN/tables.golden") steps"
