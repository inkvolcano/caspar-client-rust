#!/usr/bin/env bash
# Qt's text rendering next to the client's, glyph by glyph: draws every line
# of samples.txt with Qt (oracle/text_render, the client's Open Sans files)
# and with egui (this crate, caspar_ui::theme's fonts and text options), for
# both Qt hinting setups (oracle/text_render/*.conf) and both egui hinting
# choices, in the Flat and Light themes, and prints the totals table of
# docs/visual/text.md. Pictures go to target/visual/text/; the two committed
# ones to docs/visual/text/.
#
#   tests/visual/text/run.sh            # totals
#   VERBOSE=1 tests/visual/text/run.sh  # and every sample's row
#
# Needs: qt6-base-dev, cmake, ninja, Xvfb, python3 with Pillow.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
OUT=target/visual/text
mkdir -p "$OUT" docs/visual/text
QT=$(oracle/text_render/build.sh "$ROOT/$OUT/oracle")
cargo build -q -p caspar-visual-text
SAMPLES=tests/visual/text/samples.txt
FONTS=crates/caspar-ui/assets/fonts

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:96}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1600x1200x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

echo "| Qt hinting | Theme | egui hinting | Differing pixels | Mean grey difference | Mean width error (px) |"
echo "|---|---|---|---|---|---|"
for conf in hintslight unhinted; do
    for theme in Flat Light; do
        case $theme in
            Flat) bg='#2d2d2d' fg='#ffffff' ;;
            Light) bg='#f0f0f0' fg='#222222' ;;
        esac
        FONTCONFIG_FILE="$ROOT/oracle/text_render/$conf.conf" QT_QPA_PLATFORM=offscreen \
            "$QT" "$FONTS" "$SAMPLES" "$OUT/qt-$conf-$theme.png" "$bg" "$fg" \
            > "$OUT/qt-$conf-$theme.txt" 2> /dev/null
        for egui in hinted unhinted; do
            name="$conf-$theme-$egui"
            DISPLAY="$DISPLAY_NUMBER" WINIT_X11_SCALE_FACTOR=1 target/debug/caspar-visual-text \
                "$SAMPLES" "$OUT/rust-$name.png" "$theme" "$egui" > "$OUT/rust-$name.txt" 2> /dev/null
            python3 tests/visual/text/compare.py "$SAMPLES" "$OUT/qt-$conf-$theme.png" "$OUT/qt-$conf-$theme.txt" \
                "$OUT/rust-$name.png" "$OUT/rust-$name.txt" "$OUT/side-$name.png" > "$OUT/$name.md"
            [ -n "${VERBOSE:-}" ] && cat "$OUT/$name.md"
            tail -n 1 "$OUT/$name.md" | sed -E "s/^\| \*\*all\*\* \| \*\*([0-9]+)\*\* \| \*\*([0-9.]+)\*\* \| mean width error \*\*([0-9.]+) px\*\* \| \|/| $conf | $theme | $egui | \1 | \2 | \3 |/"
        done
    done
done
cp "$OUT/side-hintslight-Flat-hinted.png" docs/visual/text/hintslight-flat.png
cp "$OUT/side-unhinted-Flat-unhinted.png" docs/visual/text/unhinted-flat.png
