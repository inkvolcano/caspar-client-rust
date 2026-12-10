#!/usr/bin/env python3
"""Side-by-side and difference pictures of the C++ and Rust panels.

    compare.py <cpp-dir> <rust-dir> <out-dir>

For each NAME.png in both folders, writes <out-dir>/NAME.png: the C++
picture, the Rust picture and their difference (pixels that differ by more
than a little in red over a dimmed C++ picture), with a caption, and prints
one Markdown table row per picture: the heights and the share of differing
pixels over the area both pictures cover. Needs Pillow (python3-pil).
"""

import os
import sys

from PIL import Image, ImageChops, ImageDraw

GAP = 8
CAPTION = 18
THRESHOLD = 40  # summed RGB difference below which two pixels count as the same


def side_by_side(cpp, rust, name):
    w = max(cpp.width, rust.width)
    h = max(cpp.height, rust.height)
    canvas = Image.new("RGB", (w * 3 + GAP * 2, h + CAPTION), (255, 255, 255))
    draw = ImageDraw.Draw(canvas)
    canvas.paste(cpp, (0, CAPTION))
    canvas.paste(rust, (w + GAP, CAPTION))

    # Difference over the area both cover; everything only one covers counts
    # as different.
    a = Image.new("RGB", (w, h), (0, 0, 0))
    b = Image.new("RGB", (w, h), (0, 0, 0))
    a.paste(cpp, (0, 0))
    b.paste(rust, (0, 0))
    diff = ImageChops.difference(a, b)
    base = Image.eval(a.convert("L"), lambda v: v // 3).convert("RGB")
    pixels = diff.load()
    out = base.load()
    differing = 0
    for y in range(h):
        for x in range(w):
            r, g, bl = pixels[x, y]
            if r + g + bl > THRESHOLD:
                differing += 1
                out[x, y] = (255, 40, 40)
    canvas.paste(base, (w * 2 + GAP * 2, CAPTION))
    for i, text in enumerate(["C++ " + name, "Rust", "difference (red)"]):
        draw.text((i * (w + GAP) + 2, 3), text, fill=(0, 0, 0))
    return canvas, differing / float(w * h)


def main():
    cpp_dir, rust_dir, out_dir = sys.argv[1:4]
    os.makedirs(out_dir, exist_ok=True)
    print("| Scene | C++ size | Rust size | Differing pixels |")
    print("|---|---|---|---|")
    for name in sorted(os.listdir(cpp_dir)):
        if not name.endswith(".png"):
            continue
        rust_path = os.path.join(rust_dir, name)
        cpp = Image.open(os.path.join(cpp_dir, name)).convert("RGB")
        if not os.path.exists(rust_path):
            print(f"| {name[:-4]} | {cpp.width}x{cpp.height} | missing | - |")
            continue
        rust = Image.open(rust_path).convert("RGB")
        canvas, share = side_by_side(cpp, rust, name[:-4])
        # A 64-colour palette keeps the committed pictures small.
        canvas.quantize(colors=64, method=Image.Quantize.MEDIANCUT).save(
            os.path.join(out_dir, name), optimize=True
        )
        print(f"| [{name[:-4]}](media/{name}) | {cpp.width}x{cpp.height} | {rust.width}x{rust.height} | {share:.0%} |")


if __name__ == "__main__":
    main()
