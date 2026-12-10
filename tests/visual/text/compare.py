#!/usr/bin/env python3
"""Measures how far the Rust text rendering is from Qt's, sample by sample.

    compare.py <samples.txt> <qt.png> <qt.txt> <rust.png> <rust.txt> [side.png]

For each sample band: the share of pixels that differ (summed RGB difference
over 40, as the other visual comparisons count), the mean absolute difference
of grey level, and the advance widths Qt and egui give. Prints one Markdown
table row per sample and a total row; with side.png, also writes the Qt
picture, the Rust picture and their difference (tripled) stacked, for the
first SIDE_BANDS samples.
"""

import sys

from PIL import Image, ImageChops

THRESHOLD = 40
SIDE_BANDS = 6


def bands(samples):
    y = 0
    out = []
    for line in open(samples, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line or line.startswith("#"):
            continue
        px, face, text = line.split("|", 2)
        h = int(px) * 2 + 4
        out.append((y, h, f"{px} {face}", text))
        y += h
    return out


def stats(a, b):
    diff = ImageChops.difference(a, b)
    differing = 0
    total = 0
    n = a.width * a.height
    for r, g, bl in getattr(diff, "get_flattened_data", diff.getdata)():
        s = r + g + bl
        total += s
        if s > THRESHOLD:
            differing += 1
    return differing, total / 3.0, n


def main():
    samples, qt_png, qt_txt, rust_png, rust_txt = sys.argv[1:6]
    qt = Image.open(qt_png).convert("RGB")
    rust = Image.open(rust_png).convert("RGB")
    qt_w = [float(l.split("\t")[0]) for l in open(qt_txt) if l.strip()]
    rust_w = [float(l.split("\t")[0]) for l in open(rust_txt) if l.strip()]
    print("| Sample | Differing pixels | Mean grey diff | Qt width | Rust width |")
    print("|---|---|---|---|---|")
    all_diff = all_sum = all_n = 0
    width_err = 0.0
    for i, (y, h, face, text) in enumerate(bands(samples)):
        box = (0, y, qt.width, y + h)
        d, s, n = stats(qt.crop(box), rust.crop(box))
        # Ink area only: the share is of the band, which is mostly background.
        all_diff += d
        all_sum += s
        all_n += n
        width_err += abs(qt_w[i] - rust_w[i])
        print(f"| {face}: {text[:40]} | {d} | {s / n:.2f} | {qt_w[i]:.1f} | {rust_w[i]:.1f} |")
    print(
        f"| **all** | **{all_diff}** | **{all_sum / all_n:.3f}** | "
        f"mean width error **{width_err / len(qt_w):.2f} px** | |"
    )
    if len(sys.argv) > 6:
        band = bands(samples)[min(SIDE_BANDS, len(qt_w)) - 1]
        box = (0, 0, qt.width, band[0] + band[1])
        qt, rust = qt.crop(box), rust.crop(box)
        diff = ImageChops.difference(qt, rust).point(lambda v: min(255, v * 3))
        side = Image.new("RGB", (qt.width, qt.height * 3 + 8), (128, 128, 128))
        side.paste(qt, (0, 0))
        side.paste(rust, (0, qt.height + 4))
        side.paste(diff, (0, qt.height * 2 + 8))
        side.save(sys.argv[6])


if __name__ == "__main__":
    main()
