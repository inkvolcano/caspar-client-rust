#!/usr/bin/env bash
# Widget geometry of the main window, C++ vs Rust (item 407).
#
#   tools/visual/geometry/run.sh /path/to/casparcg-client [out-dir] [scene ...]
#
# Builds the C++ client (into oracle/smoke/build, as the other visual
# harnesses) and the Rust client, starts an Xvfb big enough for 250 %, dumps
# both windows' widgets per scene (run.py) and writes out-dir/report.md
# (compare.py). out-dir defaults to target/visual/geometry.
set -euo pipefail

CLIENT="${1:?usage: run.sh /path/to/casparcg-client [out-dir] [scene ...]}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
OUT="${2:-$ROOT/target/visual/geometry}"
shift $(( $# > 1 ? 2 : 1 ))
BUILD="${BUILD:-$ROOT/oracle/smoke/build}"
CPP="${CPP:-$BUILD/Shell/casparcg-client}"

if [[ ! -x "$CPP" ]]; then
    mkdir -p "$BUILD"
    cmake -S "$CLIENT/src" -B "$BUILD" -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w > "$BUILD/cmake.log"
    cmake --build "$BUILD" --target shell -j"$(nproc)" > "$BUILD/build.log"
fi
(cd "$ROOT" && CARGO_PROFILE_DEV_DEBUG=0 cargo build -q -p caspar-client)

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:94}"
Xvfb "$DISPLAY_NUMBER" -screen 0 3840x2400x24 -noreset > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

DISPLAY="$DISPLAY_NUMBER" python3 "$HERE/run.py" "$CPP" "$ROOT/target/debug/caspar-client" "$OUT" "$@"
python3 "$HERE/compare.py" "$OUT"
git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT" 2> /dev/null || true
