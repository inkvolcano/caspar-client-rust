#!/usr/bin/env bash
# Screenshot sweep for item 121: each theme at the default and large font
# sizes (and the high-contrast palette), the main window, each menu, and the
# dialogs the menus open. Runs the shell example under Xvfb.
#
#   tools/a11y/sweep.sh [out-dir]          (default target/a11y-shots)
#   SIZES="12 24" THEMES="Flat" DIALOGS="Settings" tools/a11y/sweep.sh
#
# Needs: Xvfb, xdotool, imagemagick (import), libxkbcommon-x11-0.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-$root/target/a11y-shots}
SIZES=${SIZES-"12 24 99"}
THEMES=${THEMES-"Flat Curve Light"}
CONTRAST=${CONTRAST-"off on"}
DIALOGS=${DIALOGS-"Settings About FindAndReplace ShowLog CollectBugReport RundownVersions WhatsNew"}
MENUS=${MENUS-"File Edit View Library Rundown Playout Other Help"}
mkdir -p "$out"
(cd "$root" && cargo build -q -p caspar-ui --example shell)
bin=$root/target/debug/examples/shell

display=:${SWEEP_DISPLAY:-93}
Xvfb "$display" -screen 0 1920x1080x24 -noreset >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null || true' EXIT
export DISPLAY=$display
sleep 1

home=$(mktemp -d)
shot() { # name args...
  local name=$1; shift
  HOME=$home "$bin" "$@" >"$out/$name.log" 2>&1 &
  local pid=$!
  sleep "${WAIT:-6}"
  if [[ -n "${MENU_X:-}" ]]; then
    xdotool mousemove "$MENU_X" "$MENU_Y" click 1
    sleep 1
  fi
  import -window root "$out/$name.png"
  if ! kill -0 $pid 2>/dev/null; then
    echo "$name: the shell exited (see $name.log)"
  fi
  kill $pid 2>/dev/null || true
  wait $pid 2>/dev/null || true
}

# Menu title centres at the 24 px font, measured on the shell; they scale with
# the font size.
declare -A AT24=([File]=29 [Edit]=77 [View]=132 [Library]=206 [Rundown]=302 [Playout]=412 [Other]=494 [Help]=557)
for contrast in $CONTRAST; do
  for theme in $THEMES; do
    for size in $SIZES; do
      tag=$theme-$size${contrast/on/-hc}
      tag=${tag/off/}
      export CASPAR_HIGH_CONTRAST=$([[ $contrast == on ]] && echo 1 || echo 0)
      shot "$tag-window" Theme=$theme FontSize=$size
      [[ $size == 99 ]] && continue # the window alone: see docs/accessibility-contrast.md
      for menu in $MENUS; do
        MENU_X=$(( ${AT24[$menu]} * size / 24 )) MENU_Y=$(( size * 19 / 24 )) \
          shot "$tag-menu-$menu" Theme=$theme FontSize=$size
      done
      for dialog in $DIALOGS; do
        shot "$tag-dialog-$dialog" Theme=$theme FontSize=$size --run=$dialog
      done
    done
  done
done
echo "screenshots in $out"
