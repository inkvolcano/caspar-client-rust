#!/usr/bin/env bash
# Play the playout matrix on the Rust client's own window, as build.sh plays
# it on the C++ one, and compare with the C++ capture. Writes the matrix
# table (report.py) to oracle/playout_window/build/report.md.
#
#   oracle/playout_window/rust.sh [playout_window_pvw|playout_window_more]
#
# With another scenario name it plays that one (the matrix table only for
# playout_window).
#
# Builds target/release/caspar-client; needs xvfb, xdotool and python3.
# Exits 1 when the Rust window sent anything other than
# fixtures/<name>.transcript with expected.py's rules applied.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
OUT="$HERE/build"
NAME="${1:-playout_window}"
mkdir -p "$OUT"

cargo build --release -p caspar-client --manifest-path "$ROOT/Cargo.toml"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:98}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

DISPLAY="$DISPLAY_NUMBER" python3 "$ROOT/oracle/smoke/capture.py" "$ROOT/target/release/caspar-client" \
    "$OUT/rust.$NAME" --name "$NAME"
if [ "$NAME" = playout_window ]; then
    python3 "$HERE/report.py" "$FIXTURES/$NAME.transcript" "$OUT/rust.$NAME" > "$OUT/report.md"
fi
# The C++ capture with the C++ bugs the port fixes on purpose rewritten (expected.py).
python3 "$HERE/expected.py" "$NAME" < "$FIXTURES/$NAME.transcript" > "$OUT/expected.$NAME"
if diff -u "$OUT/expected.$NAME" "$OUT/rust.$NAME"; then
    echo "the Rust window sent what the C++ client sent (bar the fixes in expected.py)"
else
    exit 1
fi
