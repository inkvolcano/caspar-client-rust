#!/usr/bin/env bash
# Qt's text rendering next to the client's, glyph by glyph: draws every line
# of samples.txt with Qt (oracle/text_render, the client's Open Sans files)
# and with egui (this crate, caspar_ui::theme's fonts and text options, drawn
# headless on the CPU as egui_glow draws), in the Flat and Light themes, and
# prints the totals tables of docs/visual/text.md. Pictures go to
# target/visual/text/; the committed ones to docs/visual/text/.
#
#   tests/visual/text/run.sh            # Linux Qt (hintslight, unhinted) at 100 % and 250 %
#   VERBOSE=1 tests/visual/text/run.sh  # and every sample's row
#   WINDOWS=<dir> tests/visual/text/run.sh
#       # and Qt on Windows: <dir> is the unzipped `text-render-windows`
#       # artifact of .github/workflows/text-render-windows.yml
#   SCALES="1 1.5 2.5" ...              # scales to compare (default "1 2.5")
#   LINUX= WINDOWS=<dir> ...            # Windows only
#
# Needs: qt6-base-dev, cmake, ninja, python3 with Pillow.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
OUT=target/visual/text
mkdir -p "$OUT" docs/visual/text
cargo build -q -p caspar-visual-text
SAMPLES=tests/visual/text/samples.txt
FONTS=crates/caspar-ui/assets/fonts
SCALES="${SCALES-1 2.5}"
LINUX="${LINUX-hintslight unhinted}"
WINDOWS="${WINDOWS:-}"
QT=""
[ -n "$LINUX" ] && QT=$(oracle/text_render/build.sh "$ROOT/$OUT/oracle")

colours() {
    case $1 in
        Flat) bg='#2d2d2d' fg='#ffffff' ;;
        Light) bg='#f0f0f0' fg='#222222' ;;
    esac
}

# compare <qt picture stem> <label> <scale> <theme>: one totals row per egui
# hinting choice.
compare() {
    local qt=$1 label=$2 scale=$3 theme=$4
    # Lay egui text out as the client does where that Qt ran: GDI's
    # whole-pixel advances on Windows at 100 % (theme::whole_pixel_advances).
    local whole=0
    [ "$label" = windows ] && [ "$scale" = 1 ] && whole=1
    for egui in hinted unhinted; do
        name="$label-$scale-$theme-$egui"
        WHOLE_PIXEL_ADVANCES=$whole target/debug/caspar-visual-text "$SAMPLES" "$OUT/rust-$name.png" "$theme" "$egui" "$scale" "$qt.txt" \
            > "$OUT/rust-$name.txt"
        SCALE=$scale python3 tests/visual/text/compare.py "$SAMPLES" "$qt.png" "$qt.txt" \
            "$OUT/rust-$name.png" "$OUT/rust-$name.txt" "$OUT/side-$name.png" > "$OUT/$name.md"
        [ -n "${VERBOSE:-}" ] && cat "$OUT/$name.md"
        tail -n 1 "$OUT/$name.md" | sed -E \
            "s/^\| \*\*all\*\* \| \*\*([0-9]+)\*\* \| \*\*([0-9.]+)\*\* \| \*\*([0-9.]+)\*\* \| \*\*([^*]+)\*\* \| mean width error \*\*([0-9.]+) px\*\* \| \| \| \| \*\*([^*]+)\*\* \|/| $label | $(awk "BEGIN{print $scale*100}") % | $theme | $egui | \1 | \2 | \3 | \4 | \5 | \6 |/"
    done
}

echo "| Qt | Scale | Theme | egui hinting | Differing pixels | Mean grey difference | Luminance difference | Ink top / bottom / right (px) | Mean width error (px) | Same elision |"
echo "|---|---|---|---|---|---|---|---|---|---|"
for scale in $SCALES; do
    for conf in $LINUX; do
        for theme in Flat Light; do
            colours $theme
            qt="$OUT/qt-$conf-$scale-$theme"
            # QT_SCALE_FACTOR makes Qt's high DPI scaling active, as a 250 %
            # screen does; text_render paints at that device pixel ratio.
            if [ "$scale" = 1 ]; then factor=; else factor=$scale; fi
            FONTCONFIG_FILE="$ROOT/oracle/text_render/$conf.conf" QT_QPA_PLATFORM=offscreen \
                QT_SCALE_FACTOR=$factor "$QT" "$FONTS" "$SAMPLES" "$qt.png" "$bg" "$fg" "$scale" \
                > "$qt.txt" 2> /dev/null
            compare "$qt" "$conf" "$scale" "$theme"
        done
    done
    if [ -n "$WINDOWS" ]; then
        for theme in Flat Light; do
            qt="$WINDOWS/qt-windows-$scale-$theme"
            [ -f "$qt.png" ] && compare "$qt" windows "$scale" "$theme"
        done
    fi
done
if [ -n "$LINUX" ]; then
    cp "$OUT/side-hintslight-1-Flat-hinted.png" docs/visual/text/hintslight-flat.png
    cp "$OUT/side-unhinted-1-Flat-unhinted.png" docs/visual/text/unhinted-flat.png
    [ -f "$OUT/side-unhinted-2.5-Light-unhinted.png" ] &&
        cp "$OUT/side-unhinted-2.5-Light-unhinted.png" docs/visual/text/linux-2.5-light-unhinted.png
fi
if [ -n "$WINDOWS" ]; then
    for scale in 1 2.5; do
        [ -f "$OUT/side-windows-$scale-Light-hinted.png" ] &&
            cp "$OUT/side-windows-$scale-Light-hinted.png" "docs/visual/text/windows-$scale-light-hinted.png"
    done
fi
