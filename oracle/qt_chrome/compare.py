#!/usr/bin/env python3
"""Puts Qt's pictures (chrome_oracle) beside the Rust gallery's crops.

    compare.py <qt png dir> <rust png dir> <out dir> [Theme ...]

For each theme and part writes <out>/<Theme>-<part>.png: Qt left, Rust
right, 4x, and prints the share of pixels that differ by more than 8 per
channel. Part positions are those qt_chrome_gallery prints.
"""
import sys
from PIL import Image

PARTS = {
    # part: (rust crop x, y, w, h or None for Qt's size)
    "scroll-v": (120, 20),
    "scroll-h": (160, 120),
    "tooltip-1": (400, 20),
    "tooltip-2": (400, 60),
}


def diff(a, b):
    w, h = min(a.width, b.width), min(a.height, b.height)
    bad = 0
    for y in range(h):
        for x in range(w):
            p, q = a.getpixel((x, y)), b.getpixel((x, y))
            if max(abs(p[i] - q[i]) for i in range(3)) > 8:
                bad += 1
    return bad / max(1, w * h)


def main():
    qt, rs, out = sys.argv[1:4]
    themes = sys.argv[4:] or ["Curve", "Flat", "Light"]
    for t in themes:
        shot = Image.open(f"{rs}/{t}.png").convert("RGB")
        for part, (x, y) in PARTS.items():
            q = Image.open(f"{qt}/{t}-{part}.png").convert("RGB")
            r = shot.crop((x, y, x + q.width, y + q.height))
            gap = 4
            pair = Image.new("RGB", (q.width * 2 + gap, q.height), (255, 0, 255))
            pair.paste(q, (0, 0))
            pair.paste(r, (q.width + gap, 0))
            pair = pair.resize((pair.width * 4, pair.height * 4), Image.NEAREST)
            pair.save(f"{out}/{t}-{part}.png")
            print(f"{t} {part} {q.width}x{q.height} differs {diff(q, r) * 100:.1f}%")


if __name__ == "__main__":
    main()
