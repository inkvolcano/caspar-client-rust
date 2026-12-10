#!/usr/bin/env bash
# Builds the dialog behaviour oracle inside a checkout of the original client,
# runs it under Xvfb and rewrites caspar-common's golden file.
#
#   oracle/dialog_behaviour/build.sh /path/to/casparcg-client
#
# Needs what tests/visual/settings/build.sh needs (the full client's Linux
# build dependencies, the oscpack submodule) and xvfb. Builds in
# <checkout>/build-oracle, shared with the other window oracles.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
client=$(cd "${1:?usage: oracle/dialog_behaviour/build.sh /path/to/casparcg-client}" && pwd)
mkdir -p "$client/src/DialogBehaviour"
cp "$here/dialog_behaviour_oracle.cpp" "$here/CMakeLists.txt" "$client/src/DialogBehaviour/"
grep -q "add_subdirectory(DialogBehaviour)" "$client/src/CMakeLists.txt" ||
    echo "add_subdirectory(DialogBehaviour)" >>"$client/src/CMakeLists.txt"
build="$client/build-oracle"
mkdir -p "$build"
cmake -S "$client/src" -B "$build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
    -DLIBVLCCORE_LIBRARY="$(ls /usr/lib/*/libvlccore.so.* | head -1)" >/dev/null
cmake --build "$build" --target dialog_behaviour_oracle -j"$(nproc)" >&2
bin=$(find "$build" -name dialog_behaviour_oracle -type f -perm -u+x | head -1)

home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
golden="$root/crates/caspar-common/tests/golden"
# Enter presses buttons such as Open Folder: nothing may really open.
mkdir -p "$home/bin"
for tool in xdg-open gio kde-open gnome-open; do printf '#!/bin/sh\nexit 0\n' >"$home/bin/$tool"; chmod +x "$home/bin/$tool"; done
export PATH="$home/bin:$PATH" BROWSER=true
HOME="$home" QT_QPA_PLATFORM=xcb xvfb-run -a -s "-screen 0 1920x1080x24" "$bin" \
    "$golden/dialog_behaviour.golden" >"$home/oracle.log" 2>&1 || { tail -20 "$home/oracle.log" >&2; exit 1; }
(cd "$client" && git rev-parse HEAD) >"$golden/dialog_behaviour.ORIGINAL_COMMIT"
echo "$(grep -c '^\[' "$golden/dialog_behaviour.golden") dialogs written to $golden/dialog_behaviour.golden"
