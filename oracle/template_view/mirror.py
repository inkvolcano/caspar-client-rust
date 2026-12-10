#!/usr/bin/env python3
"""Check that the PreviewWidget functions template_view.cpp copies are still
what PreviewWidget.cpp has (item 222).

    mirror.py PreviewWidget.cpp          check against mirror.sha256
    mirror.py PreviewWidget.cpp --write  record the current hashes

Each function is hashed from its signature line to its closing brace.
"""
import hashlib
import os
import re
import sys

FUNCTIONS = [
    "loadTemplate", "clearTemplate", "runTemplateScript", "templateDataJson",
    "templateDataString", "templateDesignSize", "fitTemplatePage",
    "templatePlay", "templateNext", "templateUpdate", "templateStop",
]
HERE = os.path.dirname(os.path.abspath(__file__))
RECORD = os.path.join(HERE, "mirror.sha256")


def bodies(source):
    lines = source.splitlines()
    out = {}
    for name in FUNCTIONS:
        start = next((i for i, l in enumerate(lines)
                      if re.match(r"^\S.*\bPreviewWidget::%s\(" % name, l)), None)
        if start is None:
            out[name] = None
            continue
        end = next(i for i in range(start, len(lines)) if lines[i] == "}")
        out[name] = hashlib.sha256("\n".join(lines[start:end + 1]).encode()).hexdigest()
    return out


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        now = bodies(f.read())
    if "--write" in sys.argv:
        with open(RECORD, "w") as f:
            for name in FUNCTIONS:
                f.write(f"{now[name]}  {name}\n")
        return 0
    with open(RECORD) as f:
        recorded = {l.split()[1]: l.split()[0] for l in f if l.strip()}
    changed = [n for n in FUNCTIONS if recorded.get(n) != now[n]]
    for name in changed:
        print(f"PreviewWidget::{name} changed since template_view.cpp copied it: "
              f"copy it again, then run mirror.py --write", file=sys.stderr)
    return 1 if changed else 0


if __name__ == "__main__":
    sys.exit(main())
