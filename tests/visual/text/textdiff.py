#!/usr/bin/env python3
"""Text-only difference of a panel picture against the C++ one.

    textdiff.py <cpp.png> <rust.png> <cpp-texts.txt>

cpp-texts.txt lists every text the C++ panel shows with its rectangle
(`text<TAB>x<TAB>y<TAB>w<TAB>h`, as tests/visual/status/golden/*.txt). Each
C++ text is looked for in the Rust picture within 48 px of where the C++ drew
it, and compared at the offset that fits best, so layout differences drop out
and what is left is how the glyphs are drawn. Texts with symbols (drawn from
other fonts) are skipped. Prints the mean grey difference over all text
pixels and the share of text pixels differing by more than 13 grey levels.
Needs numpy and Pillow.
"""

import sys

import numpy as np
from PIL import Image

SEARCH = 48


def main():
    cpp = np.asarray(Image.open(sys.argv[1]).convert("L"), dtype=np.int16)
    rust = np.asarray(Image.open(sys.argv[2]).convert("L"), dtype=np.int16)
    total = count = differing = 0
    for line in open(sys.argv[3], encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        if len(f) < 5 or not f[0].strip() or any(ord(c) > 0x2000 for c in f[0]):
            continue
        x, y, w, h = (int(v) for v in f[1:5])
        x, y = max(x, 0), max(y, 0)
        w, h = min(w, cpp.shape[1] - x), min(h, cpp.shape[0] - y)
        if w <= 2 or h <= 2:
            continue
        a = cpp[y : y + h, x : x + w]
        if a.std() < 4:
            continue
        best = None
        for dy in range(-SEARCH, SEARCH + 1):
            for dx in range(-SEARCH, SEARCH + 1):
                yy, xx = y + dy, x + dx
                if yy < 0 or xx < 0 or yy + h > rust.shape[0] or xx + w > rust.shape[1]:
                    continue
                d = np.abs(a - rust[yy : yy + h, xx : xx + w])
                s = d.mean()
                if best is None or s < best[0]:
                    best = (s, d)
        if best is None:
            continue
        s, d = best
        total += s * a.size
        count += a.size
        differing += int((d > 13).sum())
    print(f"{total / max(count, 1):.3f} {100 * differing / max(count, 1):.2f}")


if __name__ == "__main__":
    main()
