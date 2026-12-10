#!/usr/bin/env python3
"""Puts rust.json and cpp.json from read_out.py side by side (markdown), or
with --check fails when the Rust client says a control's role without a name
or says nothing at all in a scene."""
import json
import os
import re
import sys

out = sys.argv[1]
check = "--check" in sys.argv[2:]

# Orca role names that, said alone, mean a control with no name.
ROLES = ("frame", "push button", "toggle button", "entry", "text", "combo box", "spin button",
         "check box", "radio button", "menu", "menu item", "tree", "tree table", "list", "list item",
         "page tab", "panel", "filler", "unknown", "slider", "splitter", "horizontal splitter",
         "vertical splitter", "dialog", "label", "table cell", "status bar", "image", "section")
UNNAMED = re.compile(r"^(?:%s)\.?$" % "|".join(re.escape(r) for r in ROLES))


def load(kind):
    path = os.path.join(out, kind + ".json")
    return {s["scene"]: s for s in json.load(open(path))} if os.path.exists(path) else {}


rust, cpp = load("rust"), load("cpp")
if check:
    problems = []
    for scene, s in rust.items():
        if not s["spoken"]:
            problems.append(f"{scene}: nothing read out")
        for said in s["spoken"]:
            if UNNAMED.match(said.strip()):
                problems.append(f"{scene}: {said!r} (a role with no name)")
    for p in problems:
        print("orca:", p, file=sys.stderr)
    sys.exit(1 if problems or not rust else 0)


def cell(s):
    if s is None:
        return "-"
    return "<br>".join(x.replace("|", "/") for x in s["spoken"]) or "(nothing)"


print("| Scene | Keys | Rust | Qt (C++ client) |")
print("|---|---|---|---|")
for scene in list(rust) + [c for c in cpp if c not in rust]:
    keys = (rust.get(scene) or cpp.get(scene))["keys"]
    print(f"| {scene} | {keys} | {cell(rust.get(scene))} | {cell(cpp.get(scene))} |")
