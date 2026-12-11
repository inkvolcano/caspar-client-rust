#!/usr/bin/env bash
# Items 187 and 391: the C++ client's and the Rust shell's Shotbox, Trigger
# Banks, Simple Mode, Sheets, Find and Replace, readiness check, Rundown
# Versions and As-Run export, drawn from the same fixture, side by side and as
# a difference image, in each theme and scale.
#
#   tests/visual/ops/run.sh <casparcg-client build dir> [fixture...]
#
# A fixture is a folder in tests/visual/ops/fixtures: a panel (`shotbox`) or
# another state of it (`shotbox@empty`, `shotbox@playing`). Without any, all
# of them run.
#
#   THEMES="Flat Curve Light"  the Theme setting each run gets (default Flat)
#   SCALES="1 2.5"             QT_SCALE_FACTOR / WINIT_X11_SCALE_FACTOR (default 1)
#   OUT=dir                    where the pictures go
#
# With the defaults (Flat at 100 %) the pictures go to docs/visual/<fixture>/
# as before (item 187); otherwise to target/visual/ops/<Theme>@<scale>/<fixture>/
# with summary.md beside them (item 391). Each folder gets cpp, rust, side and
# diff PNGs. The C++ client must be built with oracle/visual_ops/build.sh
# first. Needs Xvfb and imagemagick.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
cpp_bin=$1/Shell/casparcg-client
shift
fixtures=("$@")
if [[ ${#fixtures[@]} -eq 0 ]]; then
  python3 "$root/tests/visual/ops/make_fixtures.py" >/dev/null
  for dir in "$root"/tests/visual/ops/fixtures/*/; do
    fixtures+=("$(basename "$dir")")
  done
fi
read -r -a themes <<<"${THEMES:-Flat}"
read -r -a scales <<<"${SCALES:-1}"
matrix=0
[[ ${#themes[@]} -gt 1 || ${#scales[@]} -gt 1 || ${themes[0]} != Flat || ${scales[0]} != 1 ]] && matrix=1
out_root=${OUT:-}
if [[ -z $out_root ]]; then
  if [[ $matrix == 1 ]]; then out_root=$root/target/visual/ops; else out_root=$root/docs/visual; fi
fi

# Panel sizes in the window (WxH, logical pixels). Dialogs open at their own
# size.
declare -A SIZE=([shotbox]=320x0 [trigger-banks]=320x260 [simple-mode]=900x560 [sheets]=420x0)

python3 "$root/tests/visual/ops/make_fixtures.py" >/dev/null
(cd "$root" && cargo build -q -p caspar-visual-ops)
rust_bin=$root/target/debug/visual-ops

display=:${VISUAL_DISPLAY:-94}
Xvfb "$display" -screen 0 3800x2500x24 -noreset >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null || true' EXIT
export DISPLAY=$display QT_QPA_PLATFORM=xcb QT_AUTO_SCREEN_SCALE_FACTOR=0
sleep 1

summary=()
for theme in "${themes[@]}"; do
for scale in "${scales[@]}"; do
for fixture_name in "${fixtures[@]}"; do
  panel=${fixture_name%%@*}
  fixture=$root/tests/visual/ops/fixtures/$fixture_name
  if [[ $matrix == 1 ]]; then out=$out_root/$theme@$scale/$fixture_name; else out=$out_root/$fixture_name; fi
  mkdir -p "$out"
  # The same rundown path for both clients: names and titles show it.
  work=/tmp/caspar-visual/$fixture_name
  rm -rf "$work" && mkdir -p "$work" && cp -r "$fixture"/. "$work"/
  # The theme, as Settings writes it.
  printf "DELETE FROM Configuration WHERE Name = 'Theme';\nINSERT INTO Configuration (Name, Value) VALUES ('Theme', '%s');\n" \
    "$theme" >>"$work/fixture.sql"
  # As-Run logs for the last N days, dated at run time (older ones are pruned).
  if [[ -f $work/asrun-days ]]; then
    mkdir -p "$work/AsRun"
    for ((d = 0; d < $(cat "$work/asrun-days"); d++)); do
      day=$(date -d "-$d day" +%F)
      printf 'Time,Action,Label,Server,Channel,Layer\n%s 09:00:00.000,Play (Rundown),Opener,Main,1,10\n' "$day" \
        >"$work/AsRun/AsRun_$day.csv"
    done
  fi
  rundown=""
  [[ -f $work/Show.xml ]] && rundown=$work/Show.xml
  find_text=""
  [[ -f $work/find.txt ]] && find_text=$(cat "$work/find.txt")
  play=""
  [[ -f $work/play ]] && play=$(cat "$work/play")
  size=${SIZE[$panel]:-0x0}

  home=$(mktemp -d)
  args=()
  [[ -n $rundown ]] && args=(-r "$rundown")
  HOME=$home QT_SCALE_FACTOR=$scale CASPAR_VISUAL_SQL=$work/fixture.sql CASPAR_VISUAL_TARGET=$panel \
    CASPAR_VISUAL_SIZE=${size/x0/x400} CASPAR_VISUAL_FIND=$find_text CASPAR_VISUAL_PLAY=$play \
    CASPAR_VISUAL_OUT=$out/cpp.png timeout 60 "$cpp_bin" "${args[@]}" >"$work/cpp.log" 2>&1 \
    || { echo "$theme@$scale $fixture_name: the C++ client failed, see $work/cpp.log"; summary+=("| $theme | $scale | $fixture_name | C++ failed | | |"); continue; }
  rm -rf "$home"

  # The Rust panel at the C++ grab's size, so the two line up; dialogs are
  # drawn on a large backdrop and trimmed to the window.
  if [[ $size == 0x0 ]]; then
    rsize=1000x760
  else
    rsize=$(identify -format '%wx%h' "$out/cpp.png")
    rsize=$(python3 -c "w,h='$rsize'.split('x'); s=float('$scale'); print(f'{round(int(w)/s)}x{round(int(h)/s)}')")
  fi
  home=$(mktemp -d)
  HOME=$home WINIT_X11_SCALE_FACTOR=$scale CASPAR_VISUAL_PLAY=$play \
    timeout 60 "$rust_bin" "$panel" "$work/fixture.sql" "$rundown" "$out/rust.png" "$rsize" \
    "$find_text" >"$work/rust.log" 2>&1 \
    || { echo "$theme@$scale $fixture_name: the Rust harness failed, see $work/rust.log"; summary+=("| $theme | $scale | $fixture_name | | Rust failed | |"); continue; }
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
  cw=$(identify -format '%w' "$out/cpp.png") ch=$(identify -format '%h' "$out/cpp.png")
  rw=$(identify -format '%w' "$out/rust.png") rh=$(identify -format '%h' "$out/rust.png")
  w=$((cw > rw ? cw : rw)) h=$((ch > rh ? ch : rh))
  compare -metric AE -fuzz 8% \
    <(convert "$out/cpp.png" -background black -extent ${w}x$h png:-) \
    <(convert "$out/rust.png" -background black -extent ${w}x$h png:-) \
    "$out/diff.png" 2>"$work/diff.txt" || true
  differ=$(cut -d' ' -f1 "$work/diff.txt")
  share=$(python3 -c "print(f'{100 * float('$differ') / ($w * $h):.1f} %')" 2>/dev/null || echo "?")
  echo "$theme@$scale $fixture_name: ${cw}x$ch vs ${rw}x$rh, $differ pixels differ ($share)"
  summary+=("| $theme | $scale | $fixture_name | ${cw}x$ch | ${rw}x$rh | $share |")
done
done
done

if [[ $matrix == 1 ]]; then
  {
    echo "| Theme | Scale | Fixture | C++ size | Rust size | Pixels that differ (8 % fuzz) |"
    echo "|---|---|---|---|---|---|"
    printf '%s\n' "${summary[@]}"
  } >"$out_root/summary.md"
  echo "wrote $out_root/summary.md"
fi
