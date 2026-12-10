#!/usr/bin/env python3
"""Compares two layout dumps (layout_carryover.cpp, layout_dump.rs).

    compare.py <cpp.txt> <rust.txt> [--title T]

The structure must match exactly: the columns in order, which panels are
shown, which column each is in and their order top to bottom. Heights are
compared as a number of pixels and listed when they differ by more than
HEIGHT_TOLERANCE_PX, without failing: how tall a panel is drawn is the visual
parity work's (docs/visual), while what is stored and read back is this
tool's. Prints a Markdown section; exits 1 on a structural difference.
"""
import sys

HEIGHT_TOLERANCE_PX = 12


def read(path):
    columns, panels = [], {}
    for line in open(path, encoding="utf-8"):
        parts = line.split()
        if not parts:
            continue
        if parts[0] == "column":
            columns.append(parts[2] if len(parts) > 2 else "")
        elif parts[0] == "panel":
            pid, col, x, y, w, h = parts[1], int(parts[2]), *map(int, parts[3:7])
            panels[pid] = (col, x, y, w, h)
    return columns, panels


def order(panels):
    by_col = {}
    for pid, (col, x, y, _w, _h) in panels.items():
        by_col.setdefault(col, []).append((y, x, pid))
    return {c: [p for _, _, p in sorted(v)] for c, v in by_col.items()}


def column_height(panels, col):
    spans = [(y, y + h) for (c, _x, y, _w, h) in panels.values() if c == col]
    return max((b for _, b in spans), default=1) - min((a for a, _ in spans), default=0) or 1


def main():
    args = sys.argv[1:]
    title = "layout"
    if "--title" in args:
        i = args.index("--title")
        title = args[i + 1]
        del args[i:i + 2]
    cpp_cols, cpp = read(args[0])
    rust_cols, rust = read(args[1])
    failures = []
    if cpp_cols != rust_cols:
        failures.append(f"columns: C++ {cpp_cols} vs Rust {rust_cols}")
    if set(cpp) != set(rust):
        failures.append(f"panels shown: only C++ {sorted(set(cpp) - set(rust))}, only Rust {sorted(set(rust) - set(cpp))}")
    co, ro = order(cpp), order(rust)
    for col in sorted(set(co) | set(ro)):
        if co.get(col) != ro.get(col):
            failures.append(f"column {col} top to bottom: C++ {co.get(col)} vs Rust {ro.get(col)}")
    rows, drawn = [], []
    for pid in sorted(set(cpp) & set(rust), key=lambda p: (cpp[p][0], cpp[p][2])):
        c, r = cpp[pid], rust[pid]
        close = abs(c[4] - r[4]) <= HEIGHT_TOLERANCE_PX
        if not close:
            drawn.append(f"{pid}: C++ {c[4]} px, Rust {r[4]} px")
        rows.append(f"| {pid} | {c[0]} | {c[4]} | {r[4]} | {'yes' if close else 'no'} |")
    print(f"### {title}\n")
    print(f"Columns (C++): {' | '.join(cpp_cols)}  \nColumns (Rust): {' | '.join(rust_cols)}\n")
    print("| Panel | Column | C++ height | Rust height | Within 12 px |\n|---|---:|---:|---:|---|")
    print("\n".join(rows))
    print()
    if failures:
        print("**Layout differs:**\n")
        for f in failures:
            print(f"- {f}")
        print()
        return 1
    print("Same layout: the same columns, panels and order." + (" Heights drawn differently: " + "; ".join(drawn) + "." if drawn else "") + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
