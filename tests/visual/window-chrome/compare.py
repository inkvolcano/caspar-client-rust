#!/usr/bin/env python3
"""Put the C++ and Rust screenshots of each scene side by side, with a
difference image, and score how far apart they are.

    compare.py CPP_DIR RUST_DIR OUT_DIR [--scale 0.5]

For every scene found in both folders it writes OUT_DIR/<scene>.png: C++ on
the left, Rust in the middle, the difference on the right (pixels that differ
by more than THRESHOLD in any channel are drawn in magenta over a faded copy
of the C++ picture). It prints one line per scene, `<scene> <percent> <bar percent>`:
the share of pixels that differ in the whole window and in the menu bar
(the top 22 rows), and writes the same lines to OUT_DIR/scores.txt. Most of
the whole-window difference is panel content, which the panel items own.

Needs Pillow (python3-pil).
"""
import os
import sys

from PIL import Image, ImageChops, ImageDraw

THRESHOLD = 24
LABEL_H = 22


def diff_image(a, b):
    d = ImageChops.difference(a, b).convert("RGB")
    # A pixel differs when any channel does.
    r, g, bl = d.point(lambda v: 255 if v > THRESHOLD else 0).split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    faded = Image.blend(a, Image.new("RGB", a.size, "white"), 0.75)
    magenta = Image.new("RGB", a.size, (255, 0, 255))
    out = Image.composite(magenta, faded, mask)
    share = sum(mask.histogram()[255:]) / float(a.size[0] * a.size[1])
    return out, share


def main():
    cpp_dir, rust_dir, out_dir = sys.argv[1:4]
    scale = 0.5
    if "--scale" in sys.argv:
        scale = float(sys.argv[sys.argv.index("--scale") + 1])
    os.makedirs(out_dir, exist_ok=True)
    scores = []
    for name in sorted(os.listdir(cpp_dir)):
        if not name.endswith(".png") or not os.path.exists(os.path.join(rust_dir, name)):
            continue
        a = Image.open(os.path.join(cpp_dir, name)).convert("RGB")
        b = Image.open(os.path.join(rust_dir, name)).convert("RGB")
        if b.size != a.size:
            b = b.crop((0, 0, a.size[0], a.size[1]))
        d, share = diff_image(a, b)
        _, bar = diff_image(a.crop((0, 0, a.size[0], 22)), b.crop((0, 0, a.size[0], 22)))
        w, h = a.size
        sheet = Image.new("RGB", (w * 3, h + LABEL_H), "white")
        draw = ImageDraw.Draw(sheet)
        for i, (label, img) in enumerate([("C++ client", a), ("Rust client", b),
                                          ("difference (%.1f%% of pixels)" % (share * 100), d)]):
            sheet.paste(img, (i * w, LABEL_H))
            draw.text((i * w + 6, 4), label, fill="black")
        if scale != 1:
            sheet = sheet.resize((int(sheet.size[0] * scale), int(sheet.size[1] * scale)), Image.LANCZOS)
        sheet.save(os.path.join(out_dir, name), optimize=True)
        scores.append("%s %.1f %.1f" % (name[:-4], share * 100, bar * 100))
        print(scores[-1], flush=True)
    with open(os.path.join(out_dir, "scores.txt"), "w") as f:
        f.write("\n".join(scores) + "\n")


if __name__ == "__main__":
    main()
