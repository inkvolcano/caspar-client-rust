#!/usr/bin/env python3
"""Side-by-side and difference images for tests/visual/whats-new.

    compare.py <cpp-dir> <rust-dir> <out-dir>

For every view both clients rendered: <out>/<view>.png holds C++ (left),
Rust (right) and, below, the difference over the area both cover (dark where
equal, bright where not). report.md lists each view's sizes and the share of
pixels that differ by more than a small tolerance.
"""
import os
import sys

from PIL import Image, ImageChops, ImageDraw

cpp_dir, rust_dir, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
GAP = 12
TOLERANCE = 24  # per channel: anti-aliasing and font hinting noise


def label(img, text):
    band = Image.new("RGB", (img.width, 18), (255, 255, 255))
    ImageDraw.Draw(band).text((4, 3), text, fill=(0, 0, 0))
    both = Image.new("RGB", (img.width, img.height + 18), (255, 255, 255))
    both.paste(band, (0, 0))
    both.paste(img, (0, 18))
    return both


rows = []
names = sorted(set(os.listdir(cpp_dir)) | set(os.listdir(rust_dir)))
for name in names:
    if not name.endswith(".png"):
        continue
    view = name[:-4]
    have_cpp = os.path.exists(os.path.join(cpp_dir, name))
    have_rust = os.path.exists(os.path.join(rust_dir, name))
    if not (have_cpp and have_rust):
        rows.append((view, "C++ only" if have_cpp else "Rust only", "", ""))
        continue
    a = Image.open(os.path.join(cpp_dir, name)).convert("RGB")
    b = Image.open(os.path.join(rust_dir, name)).convert("RGB")
    w, h = min(a.width, b.width), min(a.height, b.height)
    diff = ImageChops.difference(a.crop((0, 0, w, h)), b.crop((0, 0, w, h)))
    mask = diff.convert("L").point(lambda v: 255 if v > TOLERANCE else 0)
    differ = sum(1 for v in mask.getdata() if v) / float(w * h)
    left, right = label(a, f"C++ {a.width}x{a.height}"), label(b, f"Rust {b.width}x{b.height}")
    heat = label(Image.merge("RGB", (mask, mask, mask)), "differs (tolerance %d)" % TOLERANCE)
    sheet = Image.new(
        "RGB",
        (left.width + GAP + right.width, max(left.height, right.height) + GAP + heat.height),
        (255, 255, 255),
    )
    sheet.paste(left, (0, 0))
    sheet.paste(right, (left.width + GAP, 0))
    sheet.paste(heat, (0, max(left.height, right.height) + GAP))
    sheet.save(os.path.join(out, name))
    rows.append((view, f"{a.width}x{a.height}", f"{b.width}x{b.height}", f"{differ:.0%}"))

with open(os.path.join(out, "report.md"), "w") as f:
    f.write("| View | C++ | Rust | Pixels that differ |\n|---|---|---|---|\n")
    for row in rows:
        f.write("| %s |\n" % " | ".join(row))
print(open(os.path.join(out, "report.md")).read())
