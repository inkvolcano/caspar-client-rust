#!/usr/bin/env python3
"""Side-by-side and difference images of the rundown panel, from the shots
shoot.py took of both clients.

    python3 -I compare.py CPP_DIR RUST_DIR OUT_DIR

Each client's rundown is found in its "opened" shot by the selection: the
first row is selected when a rundown opens, and both draw a selected row with
a 1 px border of pure green (`#treeWidgetRundown::item:selected`). That
row's box gives the tree's left edge, its first row and its width.

For every scene it writes:

  <scene>-side-by-side.png  the panel of each client, C++ left, Rust right,
                            from the tab bar to the bottom of the window
                            (the timing bar included);
  <scene>-diff.png          the rows both show (the same width and height
                            from the first row), with every pixel that
                            differs by more than a little in red over a
                            dimmed C++ image.

and prints the share of differing pixels per scene, which docs/visual/rundown.md
quotes. Needs Pillow.
"""
import os
import sys

from PIL import Image, ImageChops

GREEN = (0, 255, 0)
SCALE = float(os.environ.get("SCALE", "1"))
TAB_BAR = round(26 * SCALE)  # above the first row: the rundown's tab bar
ROWS_HEIGHT = round(820 * SCALE)  # rows compared in the diff, from the first row down
# shoot.py's scenes, in its order; a scene missing from a run is skipped.
SCENES = ["opened", "multi-select", "group-collapsed", "group-expanded", "active", "frozen",
          "auto-loop", "disabled", "search", "drag", "middle", "bottom", "closed-group-opened",
          "remote-locked"]
TOLERANCE = 48  # per channel: anti-aliasing and font hinting are not differences


def first_row(path):
    """The box (left, top, right, bottom) of the pure green pixels: the
    selected first row's border."""
    image = Image.open(path).convert("RGB")
    mask = Image.new("L", image.size)
    pixels, out = image.load(), mask.load()
    width, height = image.size
    for y in range(height):
        for x in range(width):
            if pixels[x, y] == GREEN:
                out[x, y] = 255
    box = mask.getbbox()
    if box is None:
        raise SystemExit("no selected row (pure green border) in %s" % path)
    return box


def main():
    cpp_dir, rust_dir, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    cpp_box = first_row(os.path.join(cpp_dir, "opened.png"))
    rust_box = first_row(os.path.join(rust_dir, "opened.png"))
    width = min(cpp_box[2] - cpp_box[0], rust_box[2] - rust_box[0])
    for scene in SCENES:
        if not (os.path.exists(os.path.join(cpp_dir, scene + ".png"))
                and os.path.exists(os.path.join(rust_dir, scene + ".png"))):
            continue
        cpp = Image.open(os.path.join(cpp_dir, scene + ".png")).convert("RGB")
        rust = Image.open(os.path.join(rust_dir, scene + ".png")).convert("RGB")

        def panel(image, box):
            left, top, right, _ = box
            return image.crop((left - round(2 * SCALE), top - TAB_BAR, right + round(16 * SCALE), image.size[1]))

        a, b = panel(cpp, cpp_box), panel(rust, rust_box)
        gap = 8
        side = Image.new("RGB", (a.width + gap + b.width, max(a.height, b.height)), (0, 0, 0))
        side.paste(a, (0, 0))
        side.paste(b, (a.width + gap, 0))
        side.save(os.path.join(out, scene + "-side-by-side.png"))

        def rows(image, box):
            left, top = box[0], box[1]
            return image.crop((left, top, left + width, top + ROWS_HEIGHT))

        ra, rb = rows(cpp, cpp_box), rows(rust, rust_box)
        delta = ImageChops.difference(ra, rb).convert("L")
        mask = delta.point(lambda v: 255 if v > TOLERANCE else 0)
        changed = mask.histogram()[255]
        dimmed = Image.blend(ra, Image.new("RGB", ra.size, (0, 0, 0)), 0.6)
        red = Image.new("RGB", ra.size, (255, 40, 40))
        Image.composite(red, dimmed, mask).save(os.path.join(out, scene + "-diff.png"))
        print("%s: %.1f%% of %dx%d pixels differ" % (scene, 100.0 * changed / (width * ROWS_HEIGHT),
                                                       width, ROWS_HEIGHT))


if __name__ == "__main__":
    main()
