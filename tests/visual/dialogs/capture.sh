#!/usr/bin/env bash
# Every dialog, message box and input box of the C++ client and of the Rust
# client, over the same fixture, in the three themes at 100 % and 250 %,
# side by side with a difference image (item 381).
#
#   tests/visual/dialogs/capture.sh <C++ visual_dialogs binary> [out-dir] [scene...]
#
# The C++ binary comes from build.sh. THEMES (default "Flat Curve Light")
# and SCALES (default "1 2.5") narrow the sweep. Needs Xvfb, xdotool,
# imagemagick (import), python3 with Pillow, libxkbcommon-x11-0. Writes
# <out>/<theme>-<scale>/{cpp,rust,compare} and <out>/summary.md.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cpp=$(realpath "${1:?C++ visual_dialogs binary (build.sh)}")
out=$(realpath -m "${2:-$repo/target/visual/dialogs}")
shift $(($# < 2 ? $# : 2))
scenes=("$@")
themes=(${THEMES:-Flat Curve Light})
scales=(${SCALES:-1 2.5})
rm -rf "$out"
mkdir -p "$out"

(cd "$repo" && cargo build -q -p caspar-ui --example visual_dialogs)
rust="$repo/target/debug/examples/visual_dialogs"

root=$(mktemp -d)
display=:93
Xvfb $display -noreset -screen 0 4000x3000x24 >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null || true; rm -rf "$root"' EXIT
sleep 1
export DISPLAY=$display
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export LANG=C.UTF-8 TZ=UTC

# The fixture: the settings harness's (two servers, OSC outputs) on a
# database the original makes, and a server list for Import.
mkdir -p "$root/fixture" "$root/server"
cp "$here/../settings/server/casparcg.config" "$root/server/"
: >"$root/server/casparcg.exe"
cp "$here/import-servers.xml" "$root/import-servers.xml"
export VISUAL_IMPORT_FILE="$root/import-servers.xml"
HOME="$root/fixture" VISUAL_INIT_ONLY=1 "$cpp" >/dev/null 2>&1
python3 - "$root/fixture/.CasparCG/Client/Database.s3db" "$here/../settings/fixture.sql" "$root" <<'PY'
import sqlite3, sys
db, sql, root = sys.argv[1:]
con = sqlite3.connect(db)
con.executescript(open(sql).read().replace("@ROOT@", root))
con.commit()
PY

summary="$out/summary.md"
echo "| Theme | Scale | Dialog | C++ | Rust | Pixels that differ |" >"$summary"
echo "|---|---|---|---|---|---|" >>"$summary"
for theme in "${themes[@]}"; do
    for scale in "${scales[@]}"; do
        run="$out/$theme-$scale"
        mkdir -p "$run/cpp" "$run/rust"
        for side in cpp rust; do
            rm -rf "$root/$side"
            cp -r "$root/fixture" "$root/$side"
            python3 - "$root/$side/.CasparCG/Client/Database.s3db" "$theme" <<'PY'
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
con.execute("UPDATE Configuration SET Value = ? WHERE Name = 'Theme'", (sys.argv[2],))
con.commit()
PY
        done
        HOME="$root/cpp" QT_SCALE_FACTOR="$scale" GEOMETRY_OUT="$run/geometry/cpp" "$cpp" "$run/cpp" "${scenes[@]}" \
            >"$run/cpp.txt" 2>"$run/cpp.log" || true
        HOME="$root/rust" VISUAL_SCALE="$scale" CASPAR_GEOMETRY_DUMP="$run/geometry/rust" "$rust" "$run/rust" "${scenes[@]}" \
            >"$run/rust.txt" 2>"$run/rust.log" || true
        python3 "$here/../settings/compare.py" "$run/cpp" "$run/rust" "$run/compare" >/dev/null 2>&1
        tail -n +3 "$run/compare/report.md" |
            sed "s/^| /| $theme | $scale | /" >>"$summary"
    done
done
echo "summary in $summary"
