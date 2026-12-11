#!/usr/bin/env bash
# Capture what the original C++ client sends for every action on every item
# type, from the keys, the GPI box and OSC, and write it to
# crates/caspar-e2e/tests/fixtures/playout_window.transcript.
#
#   oracle/playout_window/build.sh /path/to/casparcg-client [playout_window_pvw|playout_window_more]
#
# With playout_window_pvw it captures the matrix again with the preview
# redirect on (make_fixture.py --pvw). With playout_window_more it captures the follow-up scenario instead
# (make_more.py: preview channel, movie OSC, Auto Play/Auto-Loop, GPI and
# OSC outputs, HTTP, Shell Command, a shadow server; about 2 minutes).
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
NAME="${2:-playout_window}"

case "$NAME" in
    playout_window) python3 "$HERE/make_fixture.py" ;;
    playout_window_pvw) python3 "$HERE/make_fixture.py" --pvw ;;
    playout_window_more) python3 "$HERE/make_more.py" ;;
    *) echo "unknown scenario $NAME" >&2; exit 2 ;;
esac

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
    DISPLAY="$DISPLAY_NUMBER" python3 "$SMOKE/capture.py" "$BINARY" "$BUILD/$run.$NAME" --name "$NAME"
done
if ! cmp -s "$BUILD/first.$NAME" "$BUILD/second.$NAME"; then
    diff "$BUILD/first.$NAME" "$BUILD/second.$NAME" >&2 || true
    echo "the two captures differ: not writing the transcript" >&2
    exit 1
fi

cp "$BUILD/first.$NAME" "$FIXTURES/$NAME.transcript"
git -C "$CLIENT" rev-parse HEAD > "$FIXTURES/$NAME.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$FIXTURES/$NAME.ORIGINAL_COMMIT"
echo "$NAME.transcript captured from $(cat "$FIXTURES/$NAME.ORIGINAL_COMMIT")"
