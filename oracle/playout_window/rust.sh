#!/usr/bin/env bash
# Play the playout matrix on the Rust client's own window, as build.sh plays
# it on the C++ one, and compare with the C++ capture. Writes the matrix
# table (report.py) to oracle/playout_window/build/report.md.
#
#   oracle/playout_window/rust.sh
#
# Builds target/release/caspar-client; needs xvfb, xdotool and python3.
# Exits 1 when the Rust window sent anything other than
# fixtures/playout_window.transcript.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
OUT="$HERE/build"
mkdir -p "$OUT"

cargo build --release -p caspar-client --manifest-path "$ROOT/Cargo.toml"

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:98}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1

DISPLAY="$DISPLAY_NUMBER" python3 "$ROOT/oracle/smoke/capture.py" "$ROOT/target/release/caspar-client" \
    "$OUT/rust.transcript" --name playout_window
python3 "$HERE/report.py" "$FIXTURES/playout_window.transcript" "$OUT/rust.transcript" > "$OUT/report.md"
if diff -u "$FIXTURES/playout_window.transcript" "$OUT/rust.transcript"; then
    echo "the Rust window sent what the C++ client sent"
else
    exit 1
fi
