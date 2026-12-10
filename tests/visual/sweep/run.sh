#!/usr/bin/env bash
# The visual sweep (work item 372): build both clients, then run sweep.py.
#
#   tests/visual/sweep/run.sh /path/to/casparcg-client [sweep.py options] [SCENE ...]
#
# e.g.  run.sh ~/casparcg-client dialog-*
#       run.sh ~/casparcg-client --themes Flat --scales 2.5 window
#       run.sh ~/casparcg-client --only rust menu-*     (C++ pictures kept)
#
# The C++ client is built with its own CMake under oracle/smoke/build (as
# oracle/smoke/build.sh does; reused when it is there, ~25 min on 4 cores
# the first time), the Rust client with cargo (debug). Pictures and
# summary.md go to target/visual/sweep (--out to change). docs/visual/sweep.md
# says what the harness does and what it needs.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [sweep.py options] [SCENE ...]}"
shift
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"

if [[ ! -x "$BUILD/Shell/casparcg-client" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell > "$BUILD/build.log"
fi
(cd "$ROOT" && cargo build -q -p caspar-client)
git -C "$CLIENT" rev-parse HEAD > "$HERE/ORIGINAL_COMMIT" 2> /dev/null || true

exec python3 "$HERE/sweep.py" --cpp "$BUILD/Shell/casparcg-client" \
    --rust "$ROOT/target/debug/caspar-client" "$@"
