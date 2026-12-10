#!/usr/bin/env bash
# Play fixtures/server_errors.scenario on the Rust window and compare what it
# shows with the C++ capture (server_errors.transcript), less the lines
# fixtures/server_errors.differences excuses (deliberate differences, each
# with its DIFFERENCES.md id). Writes the Rust capture to
# oracle/server_errors/build/rust.server_errors.
#
#   oracle/server_errors/rust.sh [BINARY]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"
OUT="$HERE/build"
mkdir -p "$OUT"
BINARY="${1:-}"
if [ -z "$BINARY" ]; then
    cargo build --release -p caspar-client --manifest-path "$ROOT/Cargo.toml"
    BINARY="$ROOT/target/release/caspar-client"
fi
dbus-run-session -- "$HERE/with_atspi.sh" \
    python3 "$ROOT/oracle/smoke/capture.py" "$BINARY" "$OUT/rust.server_errors" --name server_errors
python3 "$HERE/compare.py" "$FIXTURES/server_errors.transcript" "$OUT/rust.server_errors" \
    "$FIXTURES/server_errors.differences"
