#!/bin/sh
# Starts the media scanner and CasparCG Server 2.4 in <work-dir>, headless,
# and waits until the server answers and the scanner has listed the media.
#
#   start.sh <work-dir> <scanner-binary>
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
if [ -z "${DISPLAY:-}" ]; then
  Xvfb :99 -screen 0 1280x1024x24 -nolisten tcp >"$work/xvfb.log" 2>&1 &
  echo $! >"$work/xvfb.pid"
  export DISPLAY=:99
  sleep 1
fi

cd "$work"
# The scanner prints its whole environment when it starts; keep that out
# of the logs.
env -i PATH="$PATH" HOME="$work" "$scanner" >"$work/scanner.log" 2>&1 &
echo $! >"$work/scanner.pid"
casparcg-server-2.4 casparcg.config >"$work/server.log" 2>&1 &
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
