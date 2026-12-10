#!/usr/bin/env bash
# Builds the QUndoStack oracle (needs only qt6-base-dev and g++) and writes
# crates/caspar-rundown/tests/golden/undo_stack_vs_qt.{script,transcript} for
# crates/caspar-rundown/tests/undo_stack_vs_qt.rs from the test's own random
# script. Then runs the ignored live test on fresh scripts:
#
#   oracle/undo_stack/build.sh [client] [cases] [seed]
#
# The client checkout is not needed (Qt's QUndoStack is the oracle); the
# argument is taken so tools/ci/run-oracles.sh can call it like the others.
#
# About 10 s. Item 354.
set -euo pipefail
if [ -n "${1:-}" ] && [ -d "$1" ]; then shift; fi
CASES="${1:-2000}"
SEED="${2:-354}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT"
g++ -std=c++17 -O1 -fPIC "$HERE/undo_stack_oracle.cpp" -o "$OUT/undo_stack_oracle" \
    $(pkg-config --cflags --libs Qt6Core Qt6Gui)
GOLDEN="$ROOT/crates/caspar-rundown/tests/golden"
cd "$ROOT"
UNDO_STACK_WRITE_SCRIPT="$GOLDEN/undo_stack_vs_qt.script" \
    cargo test -p caspar-rundown --test undo_stack_vs_qt write_script -- --ignored --exact
"$OUT/undo_stack_oracle" < "$GOLDEN/undo_stack_vs_qt.script" > "$GOLDEN/undo_stack_vs_qt.transcript"
UNDO_STACK_ORACLE="$OUT/undo_stack_oracle" UNDO_STACK_CASES="$CASES" UNDO_STACK_SEED="$SEED" \
    cargo test -p caspar-rundown --test undo_stack_vs_qt live -- --ignored --nocapture
