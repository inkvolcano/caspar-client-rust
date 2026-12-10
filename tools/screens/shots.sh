#!/usr/bin/env bash
# Screenshots of the shell at 100%, 150% and 200% on a virtual X server, and
# the multi-monitor checks that need a real window: the cap to the work area,
# and a window brought back when its monitor goes away.
#
#   tools/screens/shots.sh [out-dir]
#
# Needs: Xvfb, xrandr, xprop, xdotool, ImageMagick `import`, and
# libxkbcommon-x11-0 (apt install xvfb x11-xserver-utils x11-utils xdotool
# imagemagick libxkbcommon-x11-0).
set -euo pipefail
out=${1:-target/screens}
mkdir -p "$out"
cargo build -q -p caspar-ui --example shell
bin=target/debug/examples/shell
display=:93

start_x() {
    Xvfb $display -noreset -screen 0 "$1" >/dev/null 2>&1 &
    xvfb=$!
    sleep 1
}
stop_x() { kill "$xvfb" 2>/dev/null || true; wait "$xvfb" 2>/dev/null || true; }
trap stop_x EXIT
export DISPLAY=$display
unset WAYLAND_DISPLAY WAYLAND_SOCKET

window_id() {
    for _ in $(seq 50); do
        id=$(xdotool search --name "CasparCG Client" 2>/dev/null | head -1 || true)
        [ -n "$id" ] && { echo "$id"; return; }
        sleep 0.2
    done
    echo "no window" >&2
    exit 1
}

geometry() { xdotool getwindowgeometry "$1" | tr '\n' ' '; echo; }

# 1. One 3840x2160 screen with a 40 px panel at the bottom, at three scales.
start_x 3840x2160x24
xprop -root -f _NET_WORKAREA 32c -set _NET_WORKAREA '0,0,3840,2120'
for scale in 1 1.5 2; do
    WINIT_X11_SCALE_FACTOR=$scale "$bin" >/dev/null 2>&1 &
    app=$!
    id=$(window_id)
    sleep 3
    echo "scale $scale: $(geometry "$id")"
    import -window "$id" "$out/shell-$scale.png"
    kill $app; wait $app 2>/dev/null || true
done
stop_x

# 2. A 1366x768 laptop (40 px task bar) at 100%: the 1460x950 window is cut
#    to 1366x728, the work area, not the monitor.
start_x 1366x768x24
xprop -root -f _NET_WORKAREA 32c -set _NET_WORKAREA '0,0,1366,728'
"$bin" >/dev/null 2>&1 &
app=$!
id=$(window_id)
sleep 3
echo "laptop: $(geometry "$id")"
import -window "$id" "$out/shell-laptop.png"
kill $app; wait $app 2>/dev/null || true
stop_x

# 3. Two 1920x1080 monitors side by side (Xvfb's own output, and a RandR
#    monitor to its right); the window is moved to the right one, which is
#    then unplugged: it comes back to the left one.
start_x 1920x1080x24
xrandr --setmonitor RIGHT 1920/510x1080/290+1920+0 none
"$bin" >/dev/null 2>&1 &
app=$!
id=$(window_id)
sleep 2
xdotool windowsize "$id" 1200 800
xdotool windowmove "$id" 2200 100
sleep 1
echo "on RIGHT: $(geometry "$id")"
xrandr --delmonitor RIGHT
sleep 5
echo "RIGHT unplugged: $(geometry "$id")"
kill $app; wait $app 2>/dev/null || true
