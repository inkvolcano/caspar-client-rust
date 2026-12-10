"""Writes docs/visual/status-sweep.md from run.sh's sweep table.

    python3 -I tests/visual/status/summary.py target/visual/status/sweep.tsv

Each row: fixture, theme, scale, pixels differing by more than 10 %, pixels
in the picture, side-by-side picture (relative to docs/visual/).
"""

import sys


def main(path):
    rows = [line.rstrip("\n").split("\t") for line in open(path, encoding="utf-8") if line.strip()]
    print("# Status panels sweep: three themes at 100 % and 250 %")
    print()
    print("Written by `tests/visual/status/run.sh` (work item 380). Each row is one")
    print("fixture drawn by the C++ client's own widgets and by the Rust panels, in one")
    print("theme at one scale. *Differing* counts the pixels that differ by more than")
    print("10 %; most of it is anti-aliasing and glyph positions (see")
    print("[status.md](status.md#accepted)). The pictures are C++, Rust, difference.")
    print()
    print("| Fixture | Theme | Scale | Differing | Side by side |")
    print("|---|---|---|---|---|")
    for name, theme, scale, differing, total, side in rows:
        try:
            share = f"{100.0 * float(differing) / float(total):.1f} %"
        except ValueError:
            share = "size differs"
        percent = f"{round(float(scale) * 100)} %"
        print(f"| {name} | {theme} | {percent} | {share} | [picture]({side}) |")


if __name__ == "__main__":
    main(sys.argv[1])
