#!/bin/sh
# Item 283: records Qt's focus after each step into the golden file.
# Needs qt6-base-dev, xvfb and openbox (Qt only re-activates the main window
# after a dialog under a window manager).
#   oracle/focus/run.sh > crates/caspar-ui/tests/golden/focus.golden
set -eu
here=$(cd "$(dirname "$0")" && pwd)
"$here/build.sh" >/dev/null
# openbox --startup runs once it manages the screen: the oracle waits for it.
xvfb-run -a sh -c "ready=\$(mktemp -u); openbox --startup \"touch \$ready\" >/dev/null 2>&1 & i=0; while [ ! -f \$ready ] && [ \$i -lt 100 ]; do sleep 0.1; i=\$((i+1)); done; rm -f \$ready; '$here/build/focus_oracle' 2>/dev/null"
