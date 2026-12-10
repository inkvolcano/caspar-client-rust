#!/usr/bin/env bash
# Visual parity for the Library and Action panels (item 183).
#
#   tests/visual/library/run.sh <casparcg-client> [cpp-build-dir] [out-dir]
#
# Renders the original client's LibraryWidget and ActionWidget (Qt 6, the
# client's own stylesheets and Open Sans) and the Rust panels from the same
# fixture database on one Xvfb display, then writes the C++ renders and the
# side-by-side and difference images to docs/visual/library/ (or out-dir);
# the Rust renders stay in target/visual/library/rust. With
# RUST_ONLY=1 the C++ side is skipped and the committed C++ renders in
# docs/visual/library/cpp/ are reused.
#
# Needs: Xvfb, ImageMagick, sqlite3, the client's build dependencies (see
# docs/visual/README.md) and libxkbcommon-x11-0.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
CLIENT="${1:?usage: run.sh <casparcg-client> [cpp-build-dir] [out-dir]}"
CBUILD="${2:-$ROOT/target/visual/cpp-build}"
OUT="${3:-$ROOT/docs/visual/library}"
WORK="$ROOT/target/visual/library"
W=290 H=640
mkdir -p "$OUT/cpp" "$OUT/compare" "$WORK/rust"
export FIXTURE="$HERE/fixture.sql"
# Light is missing from the C++ build's resources; see cpp/harness.cpp.
export STYLESHEETS="$CLIENT/src/Widgets/Stylesheets"

# name:state per theme. Every state in Flat (the default theme); the start
# state, Videos and the Action tiles in Curve and Light too.
flat=(tools audio images templates videos data presets filter device selected action-empty action-tiles)
other=(tools videos action-tiles)
shots() { local theme=$1; shift; for s in "$@"; do printf '%s-%s:%s ' "$theme" "$s" "$s"; done; }

display=:94
Xvfb $display -screen 0 1280x1024x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null || true' EXIT
sleep 1
export DISPLAY=$display
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export WINIT_X11_SCALE_FACTOR=1 QT_SCALE_FACTOR=1 QT_QPA_PLATFORM=xcb

render() { # side theme shots...
    local side=$1 theme=$2; shift 2
    local db="$WORK/$side-$theme.s3db"
    rm -f "$db"
    # shellcheck disable=SC2046
    if [ "$side" = cpp ]; then
        HOME="$WORK/home-cpp" "$harness" "$db" "$theme" "$OUT/cpp" $W $H $(shots "$theme" "$@")
    else
        HOME="$WORK/home-rust" "$ROOT/target/debug/examples/visual_library" "$db" "$theme" "$WORK/rust" $W $H $(shots "$theme" "$@")
    fi >/dev/null
}

if [ "${RUST_ONLY:-0}" != 1 ]; then
    harness=$("$HERE/cpp/build-cpp.sh" "$CLIENT" "$CBUILD")
    mkdir -p "$WORK/home-cpp"
    render cpp Flat "${flat[@]}"
    render cpp Curve "${other[@]}"
    render cpp Light "${other[@]}"
    git -C "$CLIENT" rev-parse HEAD >"$OUT/cpp/ORIGINAL_COMMIT"
fi

(cd "$ROOT" && cargo build -q -p caspar-ui --example visual_library)
mkdir -p "$WORK/home-rust"
render rust Flat "${flat[@]}"
render rust Curve "${other[@]}"
render rust Light "${other[@]}"

"$HERE/compare.sh" "$OUT/cpp" "$WORK/rust" "$OUT/compare" >"$OUT/scores.txt"
cat "$OUT/scores.txt"
