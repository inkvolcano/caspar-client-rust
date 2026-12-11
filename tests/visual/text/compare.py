#!/usr/bin/env python3
"""Measures how far the Rust text rendering is from Qt's, sample by sample.

    compare.py <samples.txt> <qt.png> <qt.txt> <rust.png> <rust.txt> [side.png]

SCALE (environment, default 1) is the device pixel ratio both pictures were
drawn at: bands are SCALE times taller in pixels.

For each sample band: the share of pixels that differ (summed RGB difference
over 40, as the other visual comparisons count), the mean absolute difference
of grey level, the same on luminance only (which leaves out ClearType's colour
fringes and measures shape alone), where the ink starts and ends vertically
and horizontally (Rust minus Qt, device pixels: the baseline and the width as
drawn), the advance widths and line heights Qt and egui give (logical pixels),
and whether the two cut the text at the same place when it is elided to 60 %
of Qt's width. Prints one Markdown table row per sample and a total row; with
side.png, also writes the Qt picture, the Rust picture and their difference
(tripled) stacked, for the first SIDE_BANDS samples.
"""

import os
import sys

from PIL import Image, ImageChops

THRESHOLD = 40
INK = 48
SIDE_BANDS = 6
SCALE = float(os.environ.get("SCALE", "1"))


def bands(samples):
    y = 0
    out = []
    for line in open(samples, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line or line.startswith("#"):
            continue
        px, face, text = line.split("|", 2)
        h = int(px) * 2 + 4
        out.append((round(y * SCALE), round(h * SCALE), f"{px} {face}", text))
        y += h
    return out


def pixels(image):
    return list(getattr(image, "get_flattened_data", image.getdata)())


def stats(a, b):
    diff = pixels(ImageChops.difference(a, b))
    differing = sum(1 for r, g, bl in diff if r + g + bl > THRESHOLD)
    total = sum(r + g + bl for r, g, bl in diff) / 3.0
    luma = sum(pixels(ImageChops.difference(a.convert("L"), b.convert("L"))))
    return differing, total, luma, a.width * a.height


def ink(image, background):
    """Top, bottom, left, right of the pixels that differ from the background."""
    grey = ImageChops.difference(image.convert("L"), Image.new("L", image.size, background))
    box = grey.point(lambda v: 255 if v > INK else 0).getbbox()
    return box  # (left, top, right, bottom) or None


def table(path):
    rows = []
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\r\n")
        if line.strip():
            rows.append(line.split("\t"))
    return rows


def main():
    samples, qt_png, qt_txt, rust_png, rust_txt = sys.argv[1:6]
    qt = Image.open(qt_png).convert("RGB")
    rust = Image.open(rust_png).convert("RGB")
    q = table(qt_txt)
    r = table(rust_txt)
    background = qt.convert("L").getpixel((qt.width - 1, 0))
    print(
        "| Sample | Differing pixels | Mean grey diff | Luminance diff | Ink top / bottom / right (Rust - Qt, px) "
        "| Qt width | Rust width | Qt height | Rust height | Same elision |"
    )
    print("|---|---|---|---|---|---|---|---|---|---|")
    all_diff = all_sum = all_luma = all_n = 0
    width_err = 0.0
    dy_top = dy_bottom = dx_right = 0
    inked = 0
    same_elision = elided = 0
    for i, (y, h, face, text) in enumerate(bands(samples)):
        box = (0, y, qt.width, y + h)
        a, b = qt.crop(box), rust.crop(box)
        d, s, l, n = stats(a, b)
        all_diff += d
        all_sum += s
        all_luma += l
        all_n += n
        qw, rw = float(q[i][0]), float(r[i][0])
        width_err += abs(qw - rw)
        ia, ib = ink(a, background), ink(b, background)
        offsets = ""
        if ia and ib:
            inked += 1
            dy_top += ib[1] - ia[1]
            dy_bottom += ib[3] - ia[3]
            dx_right += ib[2] - ia[2]
            offsets = f"{ib[1] - ia[1]:+d} / {ib[3] - ia[3]:+d} / {ib[2] - ia[2]:+d}"
        same = ""
        if len(q[i]) > 7 and len(r[i]) > 2:
            elided += 1
            same = "yes" if q[i][7] == r[i][2] else f"no: Qt `{q[i][7]}`, Rust `{r[i][2]}`"
            same_elision += q[i][7] == r[i][2]
        qh = q[i][3] if len(q[i]) > 3 else ""
        rh = f"{float(r[i][1]):g}" if len(r[i]) > 1 else ""
        print(
            f"| {face}: {text[:40]} | {d} | {s / n:.2f} | {l / n:.2f} | {offsets} "
            f"| {qw:.1f} | {rw:.1f} | {qh} | {rh} | {same} |"
        )
    inked = max(inked, 1)
    elision = f"{same_elision}/{elided}" if elided else "-"
    print(
        f"| **all** | **{all_diff}** | **{all_sum / all_n:.3f}** | **{all_luma / all_n:.3f}** "
        f"| **{dy_top / inked:+.2f} / {dy_bottom / inked:+.2f} / {dx_right / inked:+.2f}** "
        f"| mean width error **{width_err / len(q):.2f} px** | | | | **{elision}** |"
    )
    if len(sys.argv) > 6:
        band = bands(samples)[min(SIDE_BANDS, len(q)) - 1]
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
