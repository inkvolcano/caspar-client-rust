"""Writes docs/visual/clocks-sweep.md from tests/visual/clocks/run.sh's table.

    python3 -I tests/visual/clocks/table.py target/visual/clocks/table.tsv

Each row: fixture, theme, scale, pixels differing by more than 10 %, pixels
in the picture.
"""

import sys


def main(path):
    rows = [line.rstrip("\n").split("\t") for line in open(path, encoding="utf-8") if line.strip()]
    print("# Clock and Duration sweep: three themes at 100 % and 250 %")
    print()
    print("Written by `tests/visual/clocks/run.sh` (work item 429; see")
    print("[clocks.md](clocks.md)). Each row is one fixture drawn by the C++")
    print("client's own widgets and by the Rust panels. *Differing* counts the pixels")
    print("that differ by more than 10 %. The pictures are C++, Rust, difference.")
    print()
    print("| Fixture | Theme | Scale | Differing | Side by side |")
    print("|---|---|---|---|---|")
    for name, theme, scale, differing, total in rows:
        try:
            share = f"{100.0 * float(differing) / float(total):.1f} %"
        except ValueError:
            share = "size differs"
        percent = f"{round(float(scale) * 100)} %"
        print(f"| {name} | {theme} | {percent} | {share} | [picture](clocks/{name}-{theme}-{scale}.png) |")


if __name__ == "__main__":
    main(sys.argv[1])
