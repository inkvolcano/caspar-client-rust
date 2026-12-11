#!/usr/bin/env bash
# Renders the splash screen and the What's New window (top, Configurable
# Hotkeys, Dialog Positioning, OGraf, Reference Pictures From Preview, end)
# from the C++ client and from the Rust client over the same fixture home,
# then puts them side by side with a difference image (compare.py).
#
#   tests/visual/whats-new/capture.sh <C++ visual_whats_new binary> [out-dir]
#
# The C++ binary comes from build.sh. Needs Xvfb, ImageMagick (`import`, for
# the Rust splash window), python3 with Pillow, and libxkbcommon-x11-0.
# Writes <out>/cpp, <out>/rust and <out>/compare (side-by-side PNGs and
# report.md). `VISUAL_DUMP=1 <C++ binary>` prints the C++ dialog's widget
# geometry and every QTextDocument block's place, margins and line heights
# instead (what caspar-panel-settings' change_list follows).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cpp=$(realpath "${1:?C++ visual_whats_new binary (build.sh)}")
out=$(realpath -m "${2:-$repo/target/visual/whats-new}")
rm -rf "$out"
mkdir -p "$out/cpp" "$out/rust"

(cd "$repo" && cargo build -q -p caspar-ui --example visual_whats_new)
rust="$repo/target/debug/examples/visual_whats_new"

root=$(mktemp -d)
trap 'kill $xvfb 2>/dev/null || true; rm -rf "$root"' EXIT
display=:93
Xvfb $display -noreset -screen 0 1920x1080x24 >/dev/null 2>&1 &
xvfb=$!
sleep 1
export DISPLAY=$display WINIT_X11_SCALE_FACTOR=1
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export LANG=C.UTF-8 TZ=UTC

# The C++ client makes the fixture database (defaults: What's New not hidden).
mkdir -p "$root/cpp" "$root/rust"
HOME="$root/cpp" "$cpp" "$out/cpp" 2>"$out/cpp.log"
cp -r "$root/cpp/.CasparCG" "$root/rust/"
HOME="$root/rust" "$rust" "$out/rust" 2>"$out/rust.log"
python3 -W ignore "$here/compare.py" "$out/cpp" "$out/rust" "$out/compare"
