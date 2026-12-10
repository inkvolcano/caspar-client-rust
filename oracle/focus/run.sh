#!/bin/sh
# Item 283: records Qt's focus after each step into the golden file.
# Needs qt6-base-dev, xvfb and openbox (Qt only re-activates the main window
# after a dialog under a window manager).
#   oracle/focus/run.sh > crates/caspar-ui/tests/golden/focus.golden
set -eu
here=$(cd "$(dirname "$0")" && pwd)
"$here/build.sh" >/dev/null
xvfb-run -a sh -c "openbox >/dev/null 2>&1 & sleep 1; '$here/build/focus_oracle' 2>/dev/null"
