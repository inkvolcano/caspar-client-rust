#!/usr/bin/env bash
# C++ and Rust clients side by side on GNOME (Wayland) and KDE Plasma (X11),
# work item 390. See docs/visual/linux-desktops.md.
#
#   tests/visual/desktops/run.sh <casparcg-client binary> <caspar-client binary> [out-dir] [gnome|kde ...]
#
# Starts each desktop (desktop.sh), runs drive.py for both clients on it,
# then compare.py. Run as an ordinary user; out-dir defaults to
# target/visual/desktops. Build the Rust client with
# `--features caspar-client/release` (or `gtk-dialogs`) to get the file
# dialogs a release has.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
CPP="$(realpath "${1:?usage: run.sh <casparcg-client> <caspar-client> [out-dir] [desktops]}")"
RUST="$(realpath "${2:?usage: run.sh <casparcg-client> <caspar-client> [out-dir] [desktops]}")"
OUT="${3:-$ROOT/target/visual/desktops}"
shift 3 2> /dev/null || shift $#
DESKTOPS=("$@")
[[ ${#DESKTOPS[@]} -eq 0 ]] && DESKTOPS=(gnome kde)
mkdir -p "$OUT"

for desktop in "${DESKTOPS[@]}"; do
    "$HERE/desktop.sh" "$desktop" > "$OUT/$desktop-desktop.log" 2>&1 &
    pid=$!
    runtime="/tmp/caspar-desktop-$desktop-$(id -u)"
    for _ in $(seq 60); do [[ -s "$runtime/env.bus" ]] && break; sleep 0.5; done
    sleep 8
    for kind in cpp rust; do
        binary="$CPP"
        [[ "$kind" == rust ]] && binary="$RUST"
        python3 "$HERE/drive.py" "$desktop" "$kind" "$binary" "$OUT/$desktop-$kind" || true
    done
    kill "$pid" 2> /dev/null || true
    pkill -P "$pid" 2> /dev/null || true
    wait "$pid" 2> /dev/null || true
done
python3 "$HERE/compare.py" "$OUT"
