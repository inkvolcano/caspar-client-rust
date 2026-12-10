#!/usr/bin/env bash
# Run a command with an X display (Xvfb) and an AT-SPI bus with a screen
# reader announced, so both clients publish their accessibility trees.
#
#   dbus-run-session -- oracle/server_errors/with_atspi.sh COMMAND...
#
# Needs xvfb at-spi2-core dbus python3-pyatspi.
set -euo pipefail
DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1000x24 -noreset > /dev/null 2>&1 &
XVFB=$!
export DISPLAY="$DISPLAY_NUMBER"
/usr/libexec/at-spi-bus-launcher --launch-immediately > /dev/null 2>&1 &
BUS=$!
trap 'kill $XVFB $BUS 2> /dev/null || true' EXIT
sleep 2
# AccessKit (the Rust window) builds its tree only once a screen reader is on.
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status ScreenReaderEnabled b true
"$@"
