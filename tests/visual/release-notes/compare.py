#!/usr/bin/env python3
"""Qt's release-notes picture next to the Rust one, and how far apart they are.

    compare.py qt.png rust.png side.png

Prints one table row: both heights, the text lines found in each (bands of
rows with ink), and the mean and largest difference in where the matched
lines start, in px.
"""
import sys
from PIL import Image


def lines(path):
    image = Image.open(path).convert("L")
    w, h = image.size
    px = image.load()
    ink = [any(px[x, y] < 160 for x in range(w)) for y in range(h)]
    bands, start = [], None
    for y, on in enumerate(ink + [False]):
        if on and start is None:
            start = y
        elif not on and start is not None:
            bands.append(start)
            start = None
    return image, bands


qt, qt_lines = lines(sys.argv[1])
rust, rust_lines = lines(sys.argv[2])
matched = list(zip(qt_lines, rust_lines))
diffs = [abs(a - b) for a, b in matched]
side = Image.new("L", (qt.width + rust.width + 10, max(qt.height, rust.height)), 255)
side.paste(qt, (0, 0))
side.paste(rust, (qt.width + 10, 0))
side.save(sys.argv[3])
mean = sum(diffs) / len(diffs) if diffs else 0
print(f"| {qt.height} | {rust.height} | {len(qt_lines)} | {len(rust_lines)} | {mean:.1f} | {max(diffs) if diffs else 0} |")
