#!/usr/bin/env python3
"""Checks the rules in docs/unsafe.md and prints where unsafe code lives.

    python3 -I tools/unsafe-audit.py

- Every crate root (src/lib.rs, src/main.rs) either forbids unsafe code or
  denies it together with `unsafe_op_in_unsafe_fn` and
  `clippy::undocumented_unsafe_blocks`.
- Every `#[allow(unsafe_code)]` in crates/*/src is in a file that
  docs/unsafe.md names.
- Every file docs/unsafe.md names still exists.

Exits 1 and says why when a rule is broken. The compiler enforces the rest:
outside an allowed item, unsafe code does not build.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOC = os.path.join(ROOT, "docs", "unsafe.md")
FORBID = "#![forbid(unsafe_code)]"
DENY = re.compile(
    r"#!\[deny\(\s*unsafe_code,\s*unsafe_op_in_unsafe_fn,\s*clippy::undocumented_unsafe_blocks,?\s*\)\]"
)
ALLOW = "#[allow(unsafe_code)]"
# Blocks, impls, unsafe fns, and extern fns with a body (not fn pointer types).
UNSAFE = re.compile(r'\bunsafe\s*(\{|fn\b|impl\b|extern\s+"[^"]*"\s+fn\s+\w)')


def rel(path):
    return os.path.relpath(path, ROOT).replace(os.sep, "/")


def main():
    problems = []
    doc = open(DOC, encoding="utf-8").read()
    named = set(re.findall(r"`(crates/[^`]+?\.rs)`", doc))
    crates = os.path.join(ROOT, "crates")
    allowed = {}
    for crate in sorted(os.listdir(crates)):
        src = os.path.join(crates, crate, "src")
        for root_file in ("lib.rs", "main.rs"):
            path = os.path.join(src, root_file)
            if not os.path.exists(path):
                continue
            text = open(path, encoding="utf-8").read()
            if FORBID not in text and not DENY.search(text):
                problems.append(f"{rel(path)}: neither forbids unsafe_code nor denies it with the two lints")
        for dirpath, _, files in os.walk(src):
            for name in files:
                if not name.endswith(".rs"):
                    continue
                path = os.path.join(dirpath, name)
                text = open(path, encoding="utf-8").read()
                code = "\n".join(l for l in text.splitlines() if not l.lstrip().startswith("//"))
                allows = text.count(ALLOW)
                blocks = len(UNSAFE.findall(code))
                if allows or blocks:
                    allowed[rel(path)] = (allows, blocks)
                if allows and rel(path) not in named:
                    problems.append(f"{rel(path)}: allows unsafe_code but docs/unsafe.md does not list it")
    for path in sorted(named):
        if not os.path.exists(os.path.join(ROOT, path)):
            problems.append(f"docs/unsafe.md: {path} does not exist")

    width = max(len(p) for p in allowed) if allowed else 0
    print(f"{'file'.ljust(width)}  allows  unsafe")
    for path, (allows, blocks) in sorted(allowed.items()):
        print(f"{path.ljust(width)}  {allows:6}  {blocks:6}")
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
