#!/usr/bin/env python3
"""Puts rust.json and cpp.json from tools/wayland/check.py side by side."""
import json
import os
import sys

out = sys.argv[1]


def load(kind):
    path = os.path.join(out, kind + ".json")
    return {r["check"]: r for r in json.load(open(path))} if os.path.exists(path) else {}


rust, cpp = load("rust"), load("cpp")
checks = list(rust) + [c for c in cpp if c not in rust]
mark = {True: "ok", False: "**fails**", None: ""}
print("| Check | Rust | Qt (C++ client) |")
print("|---|---|---|")
for check in checks:
    cells = []
    for results in (rust, cpp):
        r = results.get(check)
        cells.append("-" if r is None else " ".join(x for x in (mark[r["ok"]], r["seen"].replace("|", "/")) if x))
    print(f"| {check} | {cells[0]} | {cells[1]} |")
