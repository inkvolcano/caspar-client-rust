#!/usr/bin/env bash
# Runs a command with an AT-SPI bus that has a screen reader announced, so
# both clients publish their accessibility trees (AccessKit builds its tree
# only then; Qt needs QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1, set here).
#
#   dbus-run-session -- tools/acceptance/with_atspi.sh COMMAND...
#
# Needs at-spi2-core dbus (and python3-pyatspi for surfaces.py).
set -euo pipefail
/usr/libexec/at-spi-bus-launcher --launch-immediately > /dev/null 2>&1 &
BUS=$!
trap 'kill $BUS 2> /dev/null || true' EXIT
sleep 2
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status ScreenReaderEnabled b true
export QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1
"$@"
