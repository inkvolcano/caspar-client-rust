#!/usr/bin/env bash
# Capture what the original C++ client shows when the server answers with a
# failure, for every command the window sends and every listing, and write
# crates/caspar-e2e/tests/fixtures/server_errors.transcript.
#
#   oracle/server_errors/build.sh /path/to/casparcg-client
#
# Builds the client as oracle/smoke/build.sh does (same needs), plus
# at-spi2-core dbus python3-pyatspi. Plays fixtures/server_errors.scenario
# twice (about 15 minutes each); the two captures must agree.
set -euo pipefail

CLIENT="${1:?usage: oracle/server_errors/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
SMOKE="$ROOT/oracle/smoke"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
BUILD="${BUILD:-$SMOKE/build}"

python3 "$HERE/make_scenario.py"
mkdir -p "$BUILD"
cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
cmake --build "$BUILD" --target shell > "$BUILD/build.log"
BINARY="$BUILD/Shell/casparcg-client"

for run in first second; do
    dbus-run-session -- "$HERE/with_atspi.sh" \
        python3 "$SMOKE/capture.py" "$BINARY" "$BUILD/$run.server_errors" --name server_errors
done
# Agree once the C++ refresh timer's stale repeats are set aside (compare.py).
if ! python3 "$HERE/compare.py" --same "$BUILD/first.server_errors" "$BUILD/second.server_errors" >&2; then
    echo "the two captures differ: not writing the transcript" >&2
    exit 1
fi
cp "$BUILD/first.server_errors" "$FIXTURES/server_errors.transcript"
git -C "$CLIENT" rev-parse HEAD > "$FIXTURES/server_errors.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$FIXTURES/server_errors.ORIGINAL_COMMIT"
echo "server_errors.transcript captured from $(cat "$FIXTURES/server_errors.ORIGINAL_COMMIT")"
