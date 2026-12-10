#!/usr/bin/env bash
# Builds the command-matrix harness against the original client (item 387)
# and runs every command of commands.txt in every state, writing
# crates/caspar-client/tests/fixtures/command_states.transcript.
#
#   oracle/command_states/build.sh /path/to/casparcg-client [cells...]
#
# Needs what oracle/smoke/build.sh needs, plus openbox and qt6 Test (in
# qt6-base-dev). BUILD (default oracle/command_states/build) keeps the CMake
# build; WORKERS (default 2) runs that many clients side by side, each on its
# own Xvfb display.
set -euo pipefail
CLIENT="$(cd "${1:?usage: build.sh <casparcg-client> [cells...]}" && pwd)"
shift
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${BUILD:-$HERE/build}"
mkdir -p "$BUILD"
BUILD="$(cd "$BUILD" && pwd)"

if [ ! -f "$BUILD/build.ninja" ]; then
    vlccore=$(ls /usr/lib/*/libvlccore.so.* 2>/dev/null | head -1 || true)
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
        ${vlccore:+-DLIBVLCCORE_LIBRARY=$vlccore} >"$BUILD/cmake.log"
fi
cmake --build "$BUILD" --target shell -j"${JOBS:-$(nproc)}" >"$BUILD/build.log"

# Main.cpp's own compile line, for harness.cpp (which #includes Main.cpp).
compile=$(ninja -C "$BUILD" -t commands shell | grep -F 'Main.cpp.o -c' | grep -F 'Shell/Main.cpp' | tail -1)
compile=${compile//-o Shell\/CMakeFiles\/shell.dir\/Main.cpp.o/-o $BUILD/command_states.o}
compile=${compile//-c $CLIENT\/src\/Shell\/Main.cpp/-c $HERE/harness.cpp -I$CLIENT/src/Shell -I$CLIENT/src/Widgets -I/usr/include/x86_64-linux-gnu/qt6/QtTest}
compile=$(sed -E 's/ -MD -MT [^ ]+ -MF [^ ]+//' <<<"$compile")
(cd "$BUILD" && eval "$compile")
# The shell's own link line, with Main.cpp.o swapped for the harness.
link=$(ninja -C "$BUILD" -t commands shell | tail -1)
link=${link//Shell\/CMakeFiles\/shell.dir\/Main.cpp.o/$BUILD/command_states.o -lQt6Test}
link=$(sed -E 's# -o Shell/casparcg-client # -o '"$BUILD"'/command_states_harness #' <<<"$link")
(cd "$BUILD" && eval "$link")

python3 "$HERE/run.py" "$BUILD/command_states_harness" "$CLIENT" "$@"
