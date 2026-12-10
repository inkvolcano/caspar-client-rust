#!/usr/bin/env bash
# The row text oracle (work item 411): what every item type's row shows in
# every playout state, in the original.
#
#   oracle/row_text/build.sh /path/to/casparcg-client
#
# Builds the autoplay oracle (oracle/autoplay/build.sh, whose `texts` and
# `config` lines this item added), writes the cases with make_cases.py and
# has the oracle play them, into
# crates/caspar-ui/tests/golden/row_text.{cases,transcript,ORIGINAL_COMMIT}.
# The port's side is caspar-ui's src/row_text_oracle.rs
# (`cargo test -p caspar-ui --lib row_text_oracle`). Needs what
# oracle/autoplay/build.sh needs; the first build takes about 15 minutes.
set -euo pipefail

CLIENT="${1:?usage: oracle/row_text/build.sh /path/to/casparcg-client}"
CLIENT="$(cd "$CLIENT" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${BUILD:-$ROOT/oracle/autoplay/build}"
GOLDEN="$ROOT/crates/caspar-ui/tests/golden"

BUILD="$BUILD" "$ROOT/oracle/autoplay/build.sh" "$CLIENT" --no-golden
python3 -I "$HERE/make_cases.py" > "$GOLDEN/row_text.cases"
# One process per case: rows left over from a case would hear the next one's
# OSC, and the original crashes deleting a rundown that holds linked clones
# (known issue 39) once the case's transcript is written.
SPLIT="$(mktemp -d)"
trap 'rm -rf "$SPLIT"' EXIT
awk -v dir="$SPLIT" '/^case /{n++; file=sprintf("%s/%04d.cases", dir, n)} {print > file}' "$GOLDEN/row_text.cases"
: > "$GOLDEN/row_text.transcript"
for cases in "$SPLIT"/*.cases; do
    name="$(head -1 "$cases" | cut -d' ' -f2-)"
    { QT_NO_GLIB=1 QT_QPA_PLATFORM=offscreen "$BUILD/autoplay_oracle" "$cases" \
        | grep -v '^\(pre\|amcp\|state\|trace\) ' > "$SPLIT/out"; } 2> /dev/null || true
    grep -qx "end $name" "$SPLIT/out" || { echo "row text oracle: case $name did not finish" >&2; exit 1; }
    cat "$SPLIT/out" >> "$GOLDEN/row_text.transcript"
done
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/row_text.ORIGINAL_COMMIT" 2> /dev/null \
    || echo unknown > "$GOLDEN/row_text.ORIGINAL_COMMIT"
echo "row text golden files written from $(cat "$GOLDEN/row_text.ORIGINAL_COMMIT")"
