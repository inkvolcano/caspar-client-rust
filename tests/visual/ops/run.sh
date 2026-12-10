#!/usr/bin/env bash
# Item 187: the C++ client's and the Rust shell's Shotbox, Trigger Banks,
# Simple Mode, Sheets, Find and Replace, readiness check and Rundown Versions,
# drawn from the same fixture, side by side and as a difference image.
#
#   tests/visual/ops/run.sh <casparcg-client build dir> [panel...]
#
# The C++ client must be built with oracle/visual_ops/build.sh first. Writes
# docs/visual/<panel>/{cpp,rust,side,diff}.png. Needs Xvfb and imagemagick.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
cpp_bin=$1/Shell/casparcg-client
shift
panels=("$@")
[[ ${#panels[@]} -gt 0 ]] || panels=(shotbox trigger-banks simple-mode sheets find-replace readiness rundown-versions)

# Panel sizes in the window (WxH). Dialogs open at their own size.
declare -A SIZE=([shotbox]=320x0 [trigger-banks]=320x260 [simple-mode]=900x560 [sheets]=420x0)
declare -A FIND=([find-replace]=anna)

python3 "$root/tests/visual/ops/make_fixtures.py" >/dev/null
(cd "$root" && cargo build -q -p caspar-visual-ops)
rust_bin=$root/target/debug/visual-ops

display=:${VISUAL_DISPLAY:-94}
Xvfb "$display" -screen 0 1920x1080x24 -noreset >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null || true' EXIT
export DISPLAY=$display
sleep 1

for panel in "${panels[@]}"; do
  fixture=$root/tests/visual/ops/fixtures/$panel
  out=$root/docs/visual/$panel
  mkdir -p "$out"
  # The same rundown path for both clients: names and titles show it.
  work=/tmp/caspar-visual/$panel
  rm -rf "$work" && mkdir -p "$work" && cp -r "$fixture"/. "$work"/
  rundown=""
  [[ -f $work/Show.xml ]] && rundown=$work/Show.xml
  size=${SIZE[$panel]:-0x0}

  home=$(mktemp -d)
  args=()
  [[ -n $rundown ]] && args=(-r "$rundown")
  HOME=$home CASPAR_VISUAL_SQL=$work/fixture.sql CASPAR_VISUAL_TARGET=$panel \
    CASPAR_VISUAL_SIZE=${size/x0/x400} CASPAR_VISUAL_FIND=${FIND[$panel]:-} \
    CASPAR_VISUAL_OUT=$out/cpp.png timeout 60 "$cpp_bin" "${args[@]}" >"$work/cpp.log" 2>&1 \
    || { echo "$panel: the C++ client failed, see $work/cpp.log"; continue; }
  rm -rf "$home"

  # The Rust panel at the C++ grab's size, so the two line up; dialogs are
  # drawn on a large backdrop and trimmed to the window.
  if [[ $size == 0x0 ]]; then
    rsize=1000x760
  else
    rsize=$(identify -format '%wx%h' "$out/cpp.png")
  fi
  home=$(mktemp -d)
  HOME=$home timeout 60 "$rust_bin" "$panel" "$work/fixture.sql" "$rundown" "$out/rust.png" "$rsize" \
    "${FIND[$panel]:-}" >"$work/rust.log" 2>&1 \
    || { echo "$panel: the Rust harness failed, see $work/rust.log"; continue; }
  rm -rf "$home"
  if [[ $size == 0x0 ]]; then
    convert "$out/rust.png" -bordercolor '#ff00ff' -border 1 -fuzz 2% -trim +repage "$out/rust.png"
  fi

  # Side by side with captions, and the difference over the common area.
  convert \( "$out/cpp.png" -background '#202020' -fill white -gravity north -splice 0x22 \
             -pointsize 14 -annotate +0+3 'C++ (Qt)' \) \
          \( "$out/rust.png" -background '#202020' -fill white -gravity north -splice 0x22 \
             -pointsize 14 -annotate +0+3 'Rust (egui)' \) \
          -background '#202020' -gravity northwest -splice 0x0 +append -bordercolor '#202020' -border 6 \
          "$out/side.png"
  w=$(( $(identify -format '%w' "$out/cpp.png") > $(identify -format '%w' "$out/rust.png") ? $(identify -format '%w' "$out/cpp.png") : $(identify -format '%w' "$out/rust.png") ))
  h=$(( $(identify -format '%h' "$out/cpp.png") > $(identify -format '%h' "$out/rust.png") ? $(identify -format '%h' "$out/cpp.png") : $(identify -format '%h' "$out/rust.png") ))
  compare -metric AE -fuzz 8% \
    <(convert "$out/cpp.png" -background black -extent ${w}x$h png:-) \
    <(convert "$out/rust.png" -background black -extent ${w}x$h png:-) \
    "$out/diff.png" 2>"$work/diff.txt" || true
  echo "$panel: $(identify -format '%wx%h' "$out/cpp.png") vs $(identify -format '%wx%h' "$out/rust.png"), $(cat "$work/diff.txt") pixels differ"
done
