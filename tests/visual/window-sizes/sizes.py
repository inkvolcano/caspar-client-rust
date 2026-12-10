#!/usr/bin/env python3
"""Compare the C++ and the Rust window at each window size (item 409).

    sizes.py CPP_DIR RUST_DIR [OUT.md]

Per scene: the window's size (C++ `PROBE top`, Rust `PROBE window`), the
C++ minimum (`PROBE topmin`), each column of the main splitter (C++ `PROBE
col ... splitter splitterVertical`, Rust `PROBE column`) and each panel box
(tests/visual/layouts/geometry.py). Edges within TOLERANCE px match. The last
line counts what matched.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "layouts"))
import geometry  # noqa: E402

TOLERANCE = geometry.TOLERANCE
TOP = re.compile(r"PROBE top \S+ \S+ (\d+)x(\d+)")
TOPMIN = re.compile(r"PROBE topmin (\d+)x(\d+)")
COL = re.compile(r"PROBE col (\d+) \S+ at (-?\d+),(-?\d+) (\d+)x(\d+) min (-?\d+) splitter (\S+)")
WINDOW = re.compile(r"PROBE window (\d+)x(\d+)")
COLUMN = re.compile(r"PROBE column (\d+) at (-?\d+),(-?\d+) (\d+)x(\d+)")


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def cpp_window(text):
    top = TOP.findall(text)
    mins = TOPMIN.findall(text)
    cols = {}
    for m in COL.finditer(text):
        if m.group(7) == "splitterVertical":
            cols[int(m.group(1))] = tuple(int(v) for v in m.groups()[1:5])
    return (tuple(map(int, top[0])) if top else None,
            tuple(map(int, mins[-1])) if mins else None,
            [cols[i] for i in sorted(cols)])


def rust_window(text):
    win = WINDOW.findall(text)
    cols = [tuple(int(v) for v in m.groups()[1:]) for m in COLUMN.finditer(text)]
    return (tuple(map(int, win[-1])) if win else None), cols


def edges(a, b):
    return (b[0] - a[0], b[1] - a[1], (b[0] + b[2]) - (a[0] + a[2]), (b[1] + b[3]) - (a[1] + a[3]))


def cells(d):
    return ["%+d" % v if abs(v) > TOLERANCE else "ok" for v in d]


def fmt(r):
    return "%d,%d %dx%d" % r if r else "-"


def main():
    cpp_dir, rust_dir = sys.argv[1], sys.argv[2]
    out = open(sys.argv[3], "w", encoding="utf-8") if len(sys.argv) > 3 else sys.stdout
    counts = {"window": [0, 0], "column": [0, 0], "panel": [0, 0]}
    summary = []
    for name in sorted(os.listdir(rust_dir)):
        if not name.endswith(".probe"):
            continue
        scene = name[:-6]
        log = os.path.join(cpp_dir, scene + ".log")
        if not os.path.exists(log):
            continue
        ctext, rtext = read(log), read(os.path.join(rust_dir, name))
        ctop, cmin, ccols = cpp_window(ctext)
        rwin, rcols = rust_window(rtext)
        print("\n### %s\n" % scene, file=out)
        print("Window: C++ %s (minimum %s), Rust %s\n" % (
            "%dx%d" % ctop if ctop else "-", "%dx%d" % cmin if cmin else "-",
            "%dx%d" % rwin if rwin else "-"), file=out)
        counts["window"][1] += 1
        win_ok = bool(ctop and rwin and abs(ctop[0] - rwin[0]) <= TOLERANCE and abs(ctop[1] - rwin[1]) <= TOLERANCE)
        counts["window"][0] += win_ok
        bad = []
        print("| column | C++ x,y wxh | Rust x,y wxh | left | top | right | bottom |", file=out)
        print("|---|---|---|---|---|---|---|", file=out)
        for i in range(max(len(ccols), len(rcols))):
            a = ccols[i] if i < len(ccols) else None
            b = rcols[i] if i < len(rcols) else None
            counts["column"][1] += 1
            if a and b:
                d = edges(a, b)
                ok = all(abs(v) <= TOLERANCE for v in d)
                counts["column"][0] += ok
                row = cells(d)
            else:
                ok, row = False, ["missing"] * 4
            if not ok:
                bad.append("column %d" % i)
            print("| %d | %s | %s | %s |" % (i, fmt(a), fmt(b), " | ".join(row)), file=out)
        cpp, rust = geometry.cpp_boxes(log), geometry.rust_boxes(os.path.join(rust_dir, name))
        print("\n| panel | C++ x,y wxh | Rust x,y wxh | left | top | right | bottom |", file=out)
        print("|---|---|---|---|---|---|---|", file=out)
        for pid in sorted(set(cpp) | set(rust), key=lambda p: (cpp.get(p, rust.get(p))[0], cpp.get(p, rust.get(p))[1])):
            a, b = cpp.get(pid), rust.get(pid)
            counts["panel"][1] += 1
            if a and b:
                d = edges(a, b)
                ok = all(abs(v) <= TOLERANCE for v in d)
                counts["panel"][0] += ok
                row = cells(d)
            else:
                ok, row = False, ["missing"] * 4
            if not ok:
                bad.append(pid)
            print("| %s | %s | %s | %s |" % (pid, fmt(a), fmt(b), " | ".join(row)), file=out)
        summary.append((scene, win_ok, bad))
    print("\n## Summary\n", file=out)
    print("| scene | window | differs |", file=out)
    print("|---|---|---|", file=out)
    for scene, win_ok, bad in summary:
        print("| %s | %s | %s |" % (scene, "ok" if win_ok else "differs", ", ".join(bad) or "-"), file=out)
    print("\n" + ", ".join("%d of %d %s sizes" % (c[0], c[1], k) if k == "window" else
                            "%d of %d %s boxes" % (c[0], c[1], k) for k, c in counts.items())
          + " match within %d px" % TOLERANCE, file=out)


if __name__ == "__main__":
    main()
