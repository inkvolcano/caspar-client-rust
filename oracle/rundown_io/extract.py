#!/usr/bin/env python3
"""Cuts whole function definitions out of the original client's sources,
unchanged, so the oracle compiles the original's own statements against
stand-in classes.

    extract.py <file.cpp> <Class::function> [<Class::function> ...]

Each definition is found by its `Class::function(` at the start of a
definition line and copied up to its closing brace."""
import re
import sys


def cut(text, name):
    pattern = re.compile(r"^[^\n;{}()=]*\b" + re.escape(name) + r"\(", re.M)
    found = [m for m in pattern.finditer(text) if not text[m.start():m.end()].lstrip().startswith("//")]
    if len(found) != 1:
        sys.exit(f"{name}: {len(found)} definitions found, expected 1")
    start = found[0].start()
    brace = text.index("{", found[0].end())
    depth = 0
    i = brace
    in_str = None
    while i < len(text):
        c = text[i]
        if in_str:
            if c == "\\":
                i += 1
            elif c == in_str:
                in_str = None
        elif c in "\"'":
            in_str = c
        elif text.startswith("//", i):
            i = text.index("\n", i)
            continue
        elif text.startswith("/*", i):
            i = text.index("*/", i) + 1
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
        i += 1
    sys.exit(f"{name}: no closing brace")


def main():
    text = open(sys.argv[1], encoding="utf-8").read().replace("\r\n", "\n")
    for name in sys.argv[2:]:
        print(cut(text, name))
        print()


if __name__ == "__main__":
    main()
