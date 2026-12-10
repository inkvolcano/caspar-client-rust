#!/usr/bin/env bash
# Release notes as Qt's QTextEdit::setMarkdown draws them (oracle/markdown)
# next to caspar_common::markdown's egui view (this crate), for the corpus
# files short enough for one screen, in Open Sans at 12 px on Qt's default
# palette. Prints the table of docs/visual/release-notes.md; side-by-side
# pictures go to target/visual/release-notes/ and docs/visual/release-notes/.
#
#   tests/visual/release-notes/run.sh
#
# Needs: qt6-base-dev, Xvfb, python3 with Pillow.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
OUT=target/visual/release-notes
mkdir -p "$OUT/qt" "$OUT/rust" docs/visual/release-notes
oracle/markdown/build.sh > /dev/null
CORPUS=crates/caspar-common/tests/markdown
FILES="features.md release-285.md release-289.md release-320.md server-download.md"
(cd "$CORPUS" && FONTS="$ROOT/crates/caspar-ui/assets/fonts" PICTURES="$ROOT/$OUT/qt" \
    QT_QPA_PLATFORM=offscreen "$ROOT/oracle/markdown/build/markdown_oracle" $FILES > /dev/null 2>&1)
cargo build -q -p caspar-visual-release-notes

DISPLAY_NUMBER="${DISPLAY_NUMBER:-:97}"
Xvfb "$DISPLAY_NUMBER" -screen 0 1200x1600x24 > /dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
sleep 1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

echo "| File | Qt height | Rust height | Qt lines | Rust lines | Mean line offset (px) | Largest (px) |"
echo "|---|---|---|---|---|---|---|"
for file in $FILES; do
    name="${file%.md}"
    DISPLAY="$DISPLAY_NUMBER" WINIT_X11_SCALE_FACTOR=1 target/debug/caspar-visual-release-notes \
        "$CORPUS/$file" "$OUT/rust/$name.png" 2> /dev/null
    row=$(python3 tests/visual/release-notes/compare.py "$OUT/qt/$name.png" "$OUT/rust/$name.png" \
        "$OUT/side-$name.png")
    echo "| $file $row"
done
for name in features release-320 server-download; do
    cp "$OUT/side-$name.png" docs/visual/release-notes/
done
