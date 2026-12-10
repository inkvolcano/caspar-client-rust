#!/usr/bin/env python3
"""Side-by-side and difference pictures of a side-by-side run (work items 373 and 389).

    compare.py CPP_DIR RUST_DIR OUT_DIR TITLE

For each scene both folders have (<theme>-<scene>.png from driver.ps1 or driver.py),
writes OUT_DIR/<scene>.png: C++ left, Rust middle, difference right
(magenta where any channel differs by more than THRESHOLD), the whole sheet
at most MAX_WIDTH wide; the full-size originals stay in CPP_DIR/RUST_DIR.
Also writes OUT_DIR/summary.md, a table of sizes and the share of pixels
that differ, which the workflow appends to the job summary.

Needs Pillow.
"""
import os
import sys

from PIL import Image, ImageChops, ImageDraw

THRESHOLD = 24
LABEL_H = 22
MAX_WIDTH = 3000


def differ(a, b):
    d = ImageChops.difference(a, b).convert("RGB")
    r, g, bl = d.point(lambda v: 255 if v > THRESHOLD else 0).split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    faded = Image.blend(a, Image.new("RGB", a.size, "white"), 0.75)
    out = Image.composite(Image.new("RGB", a.size, (255, 0, 255)), faded, mask)
    return out, sum(mask.histogram()[255:]) / float(a.size[0] * a.size[1])


def main():
    cpp_dir, rust_dir, out_dir, title = sys.argv[1:5]
    os.makedirs(out_dir, exist_ok=True)
    rows = []
    for name in sorted(set(os.listdir(cpp_dir)) | set(os.listdir(rust_dir))):
        if not name.endswith(".png"):
            continue
        scene = name[:-4]
        pa, pb = os.path.join(cpp_dir, name), os.path.join(rust_dir, name)
        if not (os.path.exists(pa) and os.path.exists(pb)):
            rows.append((scene, "-", "-", "only in " + ("C++" if os.path.exists(pa) else "Rust")))
            continue
        a = Image.open(pa).convert("RGB")
        b = Image.open(pb).convert("RGB")
        size_a, size_b = "%dx%d" % a.size, "%dx%d" % b.size
        # Compare over the larger frame, each picture from its top-left.
        w, h = max(a.width, b.width), max(a.height, b.height)
        ca, cb = Image.new("RGB", (w, h), "black"), Image.new("RGB", (w, h), "black")
        ca.paste(a, (0, 0))
        cb.paste(b, (0, 0))
        d, share = differ(ca, cb)
        sheet = Image.new("RGB", (w * 3, h + LABEL_H), "white")
        draw = ImageDraw.Draw(sheet)
        for i, (label, img) in enumerate([("C++ client " + size_a, ca), ("Rust client " + size_b, cb),
                                          ("difference (%.1f%% of pixels)" % (share * 100), d)]):
            sheet.paste(img, (i * w, LABEL_H))
            draw.text((i * w + 6, 4), label, fill="black")
        if sheet.width > MAX_WIDTH:
            f = MAX_WIDTH / float(sheet.width)
            sheet = sheet.resize((MAX_WIDTH, int(sheet.height * f)), Image.LANCZOS)
        sheet.save(os.path.join(out_dir, name), optimize=True)
        rows.append((scene, size_a, size_b, "%.1f %%" % (share * 100)))
        print(scene, size_a, size_b, "%.2f" % (share * 100), flush=True)
    with open(os.path.join(out_dir, "summary.md"), "w", encoding="utf-8") as f:
        f.write("### %s\n\n| Scene | C++ frame | Rust frame | Pixels that differ |\n|---|---|---|---|\n" % title)
        for row in rows:
            f.write("| %s |\n" % " | ".join(row))


if __name__ == "__main__":
    main()
