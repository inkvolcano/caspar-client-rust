#!/usr/bin/env bash
# Build the Settings window oracle against the original client and regenerate
# caspar-ui's golden file.
#
#   oracle/settings_window/build.sh /path/to/casparcg-client
#
# Needs what the full C++ client needs on Linux (qt6-base-dev, qt6-5compat-dev,
# libqt6sql6-sqlite, qt6-multimedia-dev, qt6-websockets-dev, libvlc-dev,
# libboost-all-dev, cmake) and the oscpack submodule. Builds the client's
# libraries in <client>/build-oracle (about ten minutes the first time), then
# links the oracle against the unchanged SettingsDialog in them and runs it
# offscreen in an empty HOME.
set -euo pipefail

CLIENT="$(cd "${1:?usage: oracle/settings_window/build.sh /path/to/casparcg-client}" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build"
BUILD="$CLIENT/build-oracle"
JOBS="${JOBS:-$(nproc)}"
mkdir -p "$OUT" "$BUILD"

VLCCORE="$(ls /usr/lib/*/libvlccore.so* 2>/dev/null | head -1)"
cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release -DLIBVLCCORE_LIBRARY="$VLCCORE" > "$OUT/settings_window_cmake.log"
make -C "$BUILD" -j"$JOBS" widgets core_resources_1 widgets_resources_1 widgets_resources_2 widgets_resources_3 > "$OUT/settings_window_make.log" 2>&1

FLAGS="$BUILD/Widgets/CMakeFiles/widgets.dir/flags.make"
DEFINES="$(sed -n 's/^CXX_DEFINES = //p' "$FLAGS")"
INCLUDES="$(sed -n 's/^CXX_INCLUDES = //p' "$FLAGS")"
RESOURCES="$(find "$BUILD/" -path '*_resources_*.dir/.rcc/*.o')"

# shellcheck disable=SC2086
g++ -std=c++17 -O1 -fPIC -w $DEFINES $INCLUDES \
    -o "$OUT/settings_window_oracle" "$HERE/settings_window_oracle.cpp" $RESOURCES \
    -Wl,--start-group \
    "$BUILD"/Widgets/libwidgets.a "$BUILD"/Core/libcore.a "$BUILD"/Caspar/libcaspar.a "$BUILD"/Common/libcommon.a \
    "$BUILD"/Gpi/libgpi.a "$BUILD"/Ndi/libndi.a "$BUILD"/Osc/libosc.a "$BUILD"/Repository/librepository.a "$BUILD"/Web/libweb.a \
    -Wl,--end-group \
    $(pkg-config --libs Qt6Widgets Qt6Sql Qt6Network Qt6Multimedia Qt6WebSockets Qt6Core5Compat) \
    -lboost_thread -lboost_chrono -lboost_atomic -lboost_system -lvlc "$VLCCORE" -lpthread -ldl

HOME_DIR="$(mktemp -d)"
trap 'rm -rf "$HOME_DIR"' EXIT
GOLDEN="$ROOT/crates/caspar-ui/tests/golden"
# Item 278: every spin box, for oracle/number_fields.
SPIN_FIELDS=1 HOME="$HOME_DIR" QT_QPA_PLATFORM=offscreen "$OUT/settings_window_oracle" \
    > "$ROOT/crates/caspar-ui/tests/golden/number_fields/settings.txt" 2> "$OUT/settings_spin.log"
rm -rf "${HOME_DIR:?}"/* "${HOME_DIR:?}"/.[!.]* 2>/dev/null || true
HOME="$HOME_DIR" QT_QPA_PLATFORM=offscreen "$OUT/settings_window_oracle" > "$GOLDEN/settings_window.golden" 2> "$OUT/settings_window.log"
(cd "$CLIENT" && git rev-parse HEAD) > "$GOLDEN/settings_window.ORIGINAL_COMMIT"
echo "$(grep -vc '^#' "$GOLDEN/settings_window.golden") inputs written to $GOLDEN/settings_window.golden"
