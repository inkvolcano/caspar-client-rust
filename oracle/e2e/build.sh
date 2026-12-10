#!/usr/bin/env bash
# Regenerate the rundown file the end-to-end test opens, by having the
# original C++ client's command classes read a description of a show and save
# it the way File > Save does.
#
#   oracle/e2e/build.sh /path/to/casparcg-client
#
# Uses the commands oracle (oracle/commands), so it needs what that needs:
# qt6-base-dev qt6-5compat-dev libboost-dev.
set -euo pipefail

CLIENT="${1:?usage: oracle/e2e/build.sh /path/to/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
FIXTURES="$ROOT/crates/caspar-e2e/tests/fixtures"

ORACLE="$ROOT/oracle/commands/build/commands_oracle"
if [ ! -x "$ORACLE" ]; then
    "$ROOT/oracle/commands/build.sh" "$CLIENT"
fi

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}"

# The oracle prints, per case: "=== name", "--- saved", the saved file, a
# blank line, "--- snapshot", the snapshot. Keep the saved file only.
"$ORACLE" rundown "$FIXTURES/show.cases" \
    | awk '/^--- saved$/ {on=1; next} /^--- snapshot$/ {on=0} on' \
    | sed -e '${/^$/d}' > "$FIXTURES/show.xml"

git -C "$CLIENT" rev-parse HEAD > "$FIXTURES/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$FIXTURES/ORIGINAL_COMMIT"
echo "show.xml written by the original at $(cat "$FIXTURES/ORIGINAL_COMMIT")"
