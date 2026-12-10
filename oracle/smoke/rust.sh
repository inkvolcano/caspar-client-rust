#!/usr/bin/env bash
# Play the smoke show on the Rust client's own window, exactly as build.sh
# plays it on the C++ one, and compare with the C++ capture.
#
#   oracle/smoke/rust.sh
#   SHOW=gateways oracle/smoke/rust.sh   (the gateway and group show)
#
# Builds target/release/caspar-client and needs xvfb, xdotool and python3.
# Exits 1 and prints the difference when the Rust window sends other
# commands than fixtures/smoke.transcript. The oracle nightly runs it right
# after oracle/smoke/build.sh (tools/ci/run-oracles.sh, smoke_rust);
# crates/caspar-e2e/tests/onair_smoke.rs checks the same show through the
# crates on every PR.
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

DISPLAY="$DISPLAY_NUMBER" python3 "$HERE/capture.py" "$ROOT/target/release/caspar-client" "$OUT/rust.transcript" --name "${SHOW:-smoke}"
if diff -u "$FIXTURES/${SHOW:-smoke}.transcript" "$OUT/rust.transcript"; then
    echo "the Rust window sent what the C++ client sent"
else
    exit 1
fi
