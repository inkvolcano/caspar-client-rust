# Fonts the committed golden files were made with

The oracles' golden files (column widths, row heights, glyph colours) were
generated in containers that have these fonts and these two fontconfig
files. A machine without them, such as a stock GitHub runner whose default
sans-serif is DejaVu Sans, lays text out differently, and the Rust tests then
differ from the regenerated files for no reason in the code.

The Oracle nightly installs the same font packages
(`tools/ci/fontconfig/packages.txt`) and copies these files to
`/etc/fonts/conf.d` before it runs any oracle:

- `12-unhinted-grayscale.conf`: no hinting and no subpixel colour, because
  the text is drawn into images, not onto a screen.
- `56-prefer-inter.conf`: Inter for `sans-serif` and the system UI names.
