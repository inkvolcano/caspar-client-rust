#!/usr/bin/env python3
"""Line and function coverage per crate, from `cargo llvm-cov report --json`.

Usage: llvm-cov-by-crate.py coverage.json > coverage.md

Files are grouped by the crate directory they live in (`crates/<name>/`);
anything outside `crates/` (registry sources, generated code) is ignored.
"""

import json
import sys
from collections import defaultdict


def crate_of(path):
    parts = path.replace("\\", "/").split("/")
    for i in range(len(parts) - 1, 0, -1):
        if parts[i - 1] == "crates":
            return parts[i]
    return None


def percent(covered, count):
    return f"{100.0 * covered / count:.1f}%" if count else "-"


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        report = json.load(f)

    totals = defaultdict(lambda: {"lines": [0, 0], "functions": [0, 0], "regions": [0, 0]})
    for data in report["data"]:
        for entry in data["files"]:
            crate = crate_of(entry["filename"])
            if crate is None:
                continue
            for key in ("lines", "functions", "regions"):
                summary = entry["summary"][key]
                totals[crate][key][0] += summary["covered"]
                totals[crate][key][1] += summary["count"]

    print("| Crate | Lines | Functions | Regions |")
    print("|---|---:|---:|---:|")
    whole = {"lines": [0, 0], "functions": [0, 0], "regions": [0, 0]}
    for crate in sorted(totals):
        row = totals[crate]
        cells = []
        for key in ("lines", "functions", "regions"):
            covered, count = row[key]
            whole[key][0] += covered
            whole[key][1] += count
            cells.append(f"{percent(covered, count)} ({covered}/{count})")
        print(f"| `{crate}` | " + " | ".join(cells) + " |")
    cells = [f"{percent(*whole[key])} ({whole[key][0]}/{whole[key][1]})" for key in ("lines", "functions", "regions")]
    print("| **workspace** | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
