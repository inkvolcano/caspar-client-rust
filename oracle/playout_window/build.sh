#!/usr/bin/env bash
# Capture what the original C++ client sends for every action on every item
# type, from the keys, the GPI box and OSC, and write it to
# crates/caspar-e2e/tests/fixtures/playout_window.transcript.
#
#   oracle/playout_window/build.sh /path/to/casparcg-client
#
# Same build and needs as oracle/smoke/build.sh (it reuses that build
# directory). Regenerates the fixture first (make_fixture.py), then plays
# fixtures/playout_window.scenario twice under Xvfb; the two captures must
# agree. About 20 minutes per capture.
set -euo pipefail

CLIENT="${1:?usage: oracle/playout_window/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
SMOKE="$ROOT/oracle/smoke"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
BUILD="${BUILD:-$SMOKE/build}"

python3 "$HERE/make_fixture.py"

mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
cmake --build "$BUILD" --target shell > "$BUILD/build.log"
BINARY="$BUILD/Shell/casparcg-client"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:97}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

for run in first second; do
    DISPLAY="$DISPLAY_NUMBER" python3 "$SMOKE/capture.py" "$BINARY" "$BUILD/$run.playout_window" --name playout_window
done
if ! cmp -s "$BUILD/first.playout_window" "$BUILD/second.playout_window"; then
    diff "$BUILD/first.playout_window" "$BUILD/second.playout_window" >&2 || true
    echo "the two captures differ: not writing the transcript" >&2
    exit 1
fi

cp "$BUILD/first.playout_window" "$FIXTURES/playout_window.transcript"
git -C "$CLIENT" rev-parse HEAD > "$FIXTURES/playout_window.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$FIXTURES/playout_window.ORIGINAL_COMMIT"
echo "playout_window.transcript captured from $(cat "$FIXTURES/playout_window.ORIGINAL_COMMIT")"
