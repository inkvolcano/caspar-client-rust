#!/bin/sh
# Oracle for caspar-panel-settings' server import (item 332): what the
# original's ImportDeviceDialog::setImportFile reads from a CasparCG.xml
# export, broken files included, through boost::property_tree.
#
#   oracle/import_devices/build.sh
#
# Needs g++, pkg-config, qt6-base-dev and libboost-dev. Writes
# crates/caspar-panel-settings/tests/golden/import_devices.txt, which
# tests/import_devices.rs replays without Boost or Qt.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/import_devices"
mkdir -p "$build" "$root/crates/caspar-panel-settings/tests/golden"
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) "$here/oracle.cpp" $(pkg-config --libs Qt6Core) -o "$build/oracle"
python3 -I "$here/gen_cases.py" > "$build/cases.txt"
(cd "$build" && ./oracle cases.txt) > "$root/crates/caspar-panel-settings/tests/golden/import_devices.txt"
echo "wrote crates/caspar-panel-settings/tests/golden/import_devices.txt ($(wc -l < "$build/cases.txt") cases)"
