#!/bin/sh
# Starts the media scanner and CasparCG Server in <work-dir>, headless, and
# waits until the server answers and the scanner has listed the media.
#
#   start.sh <work-dir> <scanner-binary>
#
# CASPAR_SERVER_VERSION picks the server install.sh installed: 2.3 (Ubuntu's
# own 2.3.3 LTS package, `casparcg`), 2.4 (default) or 2.5.
#
# Logs: <work-dir>/server.log, <work-dir>/scanner.log, <work-dir>/log/.
# Stop with stop.sh <work-dir>.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work="$1"
scanner="$2"

mkdir -p "$work/data" "$work/log"
cp "$here/casparcg.config" "$work/"
rm -rf "$work/template"
cp -r "$here/template" "$work/template"
"$here/media.sh" "$work"

# The server needs an X display for its OpenGL mixer, even with no screen
# consumer. Mesa's software renderer is enough.
# -noreset: otherwise Xvfb starts over when its last client goes away, as when
# tests/restart.rs kills the server, and a server started in that moment gives
# up with "Failed to open X11 display".
if [ -z "${DISPLAY:-}" ]; then
  Xvfb :99 -screen 0 1280x1024x24 -nolisten tcp -noreset >"$work/xvfb.log" 2>&1 &
  echo $! >"$work/xvfb.pid"
  export DISPLAY=:99
  # Wait for its socket: on a busy machine one second is not always enough,
  # and the server gives up at once without a display.
  for _ in $(seq 1 50); do
    [ -S /tmp/.X11-unix/X99 ] && break
    sleep 0.2
  done
fi

cd "$work"
# The scanner prints its whole environment when it starts; keep that out
# of the logs.
env -i PATH="$PATH" HOME="$work" "$scanner" >"$work/scanner.log" 2>&1 &
echo $! >"$work/scanner.pid"
case "${CASPAR_SERVER_VERSION:-2.4}" in
  2.3) server=casparcg ;;
  *) server="casparcg-server-${CASPAR_SERVER_VERSION:-2.4}" ;;
esac
"$server" casparcg.config >"$work/server.log" 2>&1 &
echo $! >"$work/server.pid"

amcp() {
  { printf '%s\r\n' "$1"; sleep 1; } | timeout 3 nc 127.0.0.1 5250 2>/dev/null || true
}

for _ in $(seq 1 60); do
  if amcp "CLS" | grep -q '"AMB"'; then
    echo "CasparCG Server is up:"
    amcp "VERSION"
    exit 0
  fi
  sleep 1
done
echo "CasparCG Server did not come up; its log:" >&2
tail -50 "$work/server.log" >&2
tail -20 "$work/scanner.log" >&2
exit 1
