#!/usr/bin/env bash
# Renders the Settings dialog (every section and part) and the server, OSC
# output and Server Config dialogs from the C++ client and from the Rust
# client over the same fixture, then puts them side by side with a
# difference image (compare.py).
#
#   tests/visual/settings/capture.sh <C++ visual_settings binary> [out-dir]
#
# The C++ binary comes from build.sh. Needs Xvfb, python3 with Pillow, and
# libxkbcommon-x11-0 for the Rust window. Writes <out>/cpp, <out>/rust and
# <out>/compare (side-by-side PNGs and report.md).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cpp=$(realpath "${1:?C++ visual_settings binary (build.sh)}")
out=$(realpath -m "${2:-$repo/target/visual/settings}")
rm -rf "$out"
mkdir -p "$out/cpp" "$out/rust"

(cd "$repo" && cargo build -q -p caspar-ui --example visual_settings)
rust="$repo/target/debug/examples/visual_settings"

root=$(mktemp -d)
trap 'kill $xvfb 2>/dev/null || true; rm -rf "$root"' EXIT
display=:94
Xvfb $display -noreset -screen 0 1600x1200x24 >/dev/null 2>&1 &
xvfb=$!
sleep 1
export DISPLAY=$display
# The pointer starts in the middle of the screen, over the dialog: a hovered
# field draws its tooltip and hover colours into the picture. Park it.
command -v xdotool >/dev/null && xdotool mousemove 0 0 || true
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export LANG=C.UTF-8 TZ=UTC

# The fixture: a database the original makes, with fixture.sql on it, and a
# server folder for Server Config (casparcg.exe beside casparcg.config, as
# ServerProcessControl::serverExecutableFor looks for it).
mkdir -p "$root/fixture" "$root/server"
cp "$here/server/casparcg.config" "$root/server/"
: >"$root/server/casparcg.exe"
HOME="$root/fixture" VISUAL_INIT_ONLY=1 "$cpp" >/dev/null 2>&1
python3 - "$root/fixture/.CasparCG/Client/Database.s3db" "$here/fixture.sql" "$root" <<'PY'
import sqlite3, sys
db, sql, root = sys.argv[1:]
con = sqlite3.connect(db)
con.executescript(open(sql).read().replace("@ROOT@", root))
con.commit()
PY
cp -r "$root/fixture" "$root/cpp"
cp -r "$root/fixture" "$root/rust"

HOME="$root/cpp" GEOMETRY_OUT="$out/geometry/cpp" "$cpp" "$out/cpp" 2>"$out/cpp.log"
HOME="$root/rust" CASPAR_GEOMETRY_DUMP="$out/geometry/rust" "$rust" "$out/rust" 2>"$out/rust.log"
python3 "$here/compare.py" "$out/cpp" "$out/rust" "$out/compare"
