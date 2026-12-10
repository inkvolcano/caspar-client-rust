#!/usr/bin/env bash
# Capture what the original C++ client sends for the on-air smoke show, and
# write it to crates/caspar-e2e/tests/fixtures/smoke.transcript.
#
#   oracle/smoke/build.sh /path/to/casparcg-client
#   SHOW=gateways oracle/smoke/build.sh /path/to/casparcg-client
#
# SHOW picks fixtures/<SHOW>.{xml,scenario} and writes <SHOW>.transcript
# (default smoke; gateways is the gateway and group show of item 221).
#
# Builds the whole client (Shell/casparcg-client) with CMake, then runs it
# under Xvfb against fake_server.py with fixtures/smoke.xml open and plays
# fixtures/smoke.scenario: key presses through xdotool, a GPI box on a pty,
# OSC on the control port. The capture is run twice and must come out the
# same both times.
#
# Needs (Debian/Ubuntu): cmake ninja-build qt6-base-dev qt6-5compat-dev
# qt6-multimedia-dev qt6-websockets-dev libqt6sql6-sqlite libboost-dev
# libboost-thread-dev libboost-chrono-dev libvlc-dev libvlccore-dev
# gstreamer1.0-plugins-base gstreamer1.0-plugins-good (QMediaPlayer crashes
# at start without them) xvfb xdotool libxkbcommon-x11-0 python3.
set -euo pipefail

CLIENT="${1:?usage: oracle/smoke/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
BUILD="${BUILD:-$HERE/build}"
SHOW="${SHOW:-smoke}"


mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
cmake --build "$BUILD" --target shell > "$BUILD/build.log"
BINARY="$BUILD/Shell/casparcg-client"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:97}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

DISPLAY="$DISPLAY_NUMBER" python3 "$HERE/capture.py" "$BINARY" "$BUILD/first.transcript" --name "$SHOW"
DISPLAY="$DISPLAY_NUMBER" python3 "$HERE/capture.py" "$BINARY" "$BUILD/second.transcript" --name "$SHOW"
if ! cmp -s "$BUILD/first.transcript" "$BUILD/second.transcript"; then
    diff "$BUILD/first.transcript" "$BUILD/second.transcript" >&2 || true
    echo "the two captures differ: not writing the transcript" >&2
    exit 1
fi

cp "$BUILD/first.transcript" "$FIXTURES/$SHOW.transcript"
git -C "$CLIENT" rev-parse HEAD > "$FIXTURES/$SHOW.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$FIXTURES/$SHOW.ORIGINAL_COMMIT"
echo "$SHOW.transcript captured from $(cat "$FIXTURES/$SHOW.ORIGINAL_COMMIT")"
