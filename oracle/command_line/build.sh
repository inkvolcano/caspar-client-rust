#!/usr/bin/env bash
# The command line of the original client (src/Shell/Main.cpp), against Qt.
#
#   oracle/command_line/build.sh /path/to/casparcg-client
#
# Cuts CommandLineArgs, CommandLineParseResult and parseCommandLine out of
# src/Shell/Main.cpp unchanged, builds them with the switch after it in a
# QApplication, and runs it once per line of cases.txt, under the program
# name caspar-client, so QApplication takes its own options out of argv first
# as it does in the client. Writes
# crates/caspar-client/tests/golden/command_line.golden, which
# tests/command_line.rs replays against the Rust binary and parser.
#
# Needs qt6-base-dev and a display for the xcb platform (Xvfb is started when
# DISPLAY is unset), because -geometry, -title, -icon and the xcb plugin's own
# options are only Qt's on xcb.
set -euo pipefail

CLIENT="${1:?usage: oracle/command_line/build.sh /path/to/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-client/tests/golden/command_line.golden"
mkdir -p "$OUT"

# From "struct CommandLineArgs" to the end of the enum after it, and the
# whole of parseCommandLine.
awk '
    /^struct CommandLineArgs/ { copy = 1 }
    /^CommandLineParseResult parseCommandLine/ { copy = 1; fn = 1 }
    copy { print }
    copy && !fn && /^};/ && seen_enum { copy = 0 }
    /^enum CommandLineParseResult/ { seen_enum = 1 }
    copy && fn && /^}/ { copy = 0; fn = 0 }
' "$CLIENT/src/Shell/Main.cpp" > "$OUT/parse_command_line.inc"
grep -q "parser.addOption" "$OUT/parse_command_line.inc" || { echo "parseCommandLine not found in Main.cpp" >&2; exit 1; }

g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Widgets) \
    -I"$OUT" -o "$OUT/caspar-client" "$HERE/command_line_oracle.cpp" $(pkg-config --libs Qt6Widgets)

if [ -z "${DISPLAY:-}" ]; then
    Xvfb :97 -screen 0 1280x1024x24 >/dev/null 2>&1 &
    XVFB=$!
    trap 'kill $XVFB' EXIT
    export DISPLAY=:97
    sleep 1
fi
unset QT_QPA_PLATFORM
export XDG_RUNTIME_DIR="$OUT/runtime"
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"

{
    echo "# Written by oracle/command_line/build.sh against Qt $(pkg-config --modversion Qt6Core) on xcb."
    while IFS= read -r line; do
        case "$line" in \#*) continue ;; esac
        args=()
        if [ -n "$line" ]; then
            for word in $line; do
                if [ "$word" = "<empty>" ]; then args+=(""); else args+=("$word"); fi
            done
        fi
        echo "### $line"
        set +e
        output="$(cd "$OUT" && PATH="$OUT:$PATH" caspar-client "${args[@]}" 2>/dev/null)"
        code=$?
        set -e
        printf '%s\n' "$output"
        echo "exit $code"
    done < "$HERE/cases.txt"
} > "$GOLDEN"
git -C "$CLIENT" rev-parse HEAD > "${GOLDEN%.golden}.ORIGINAL_COMMIT" 2>/dev/null || true
echo "wrote $GOLDEN"
