#!/usr/bin/env python3
"""List the stand-ins left in the port, against an allow-list (item 315).

    python3 -I tools/ci/stand-ins.py            # the report
    python3 -I tools/ci/stand-ins.py --check    # CI: fail on a new or a stale entry
    python3 -I tools/ci/stand-ins.py --count    # how many are left (docs/coverage.md)

A stand-in is code that holds the place of the real thing until it is joined
on. It shows as one of:

- a phrase in any `.rs` file or `DIFFERENCES.md` of the repository (every
  workspace member, not only `crates/`; `target/` skipped): "stand-in",
  "move it at merge", or "until ... lands";
- a crate-local Qt or glue file: `qt.rs`, `qjson.rs`, `deps.rs` or
  `pending_*.rs` under a `src/` folder (Qt behaviour belongs in qtcompat / caspar_common::qt_json,
  panel glue in the crate that owns it).

Each one that is meant to stay is listed in `tools/ci/stand-ins-allow.json`
with the reason and the work item that removes it (`"left": true`), or as
a hit that only uses the word (a test fake, a note that one is gone:
`"left": false`). `--check` fails
on a hit that is not listed (a new stand-in) and on a listed one that is
gone (so the list never claims more than is there).

Entries match by path and the trimmed text of the line (not its number), so
code moving inside a file does not break the check. A file entry has an
empty "text".
"""

import argparse
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
ALLOW = Path(__file__).resolve().parent / "stand-ins-allow.json"

PHRASES = re.compile(
    r"stand-in|move it at merge|\buntil\b[^.\n]{0,80}?\blands\b",
    re.IGNORECASE,
)
LOCAL_FILES = {"qt.rs", "qjson.rs", "deps.rs"}
# A DIFFERENCES.md entry id (`difference: panel-status/no-stand-ins-left`) is a
# name, not a stand-in: taken out before the phrases are looked for.
DIFFERENCE_ID = re.compile(r"difference: [\w/.-]+")


SKIP_DIRS = {"target", ".git", "node_modules"}


def sources(root):
    """Every .rs file and DIFFERENCES.md in the repository (every workspace
    member: crates/, xtask, tests/*, fuzz), outside build output."""
    found = []
    for folder, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            if name.endswith(".rs") or name == "DIFFERENCES.md":
                path = Path(folder) / name
                found.append((path, path.relative_to(root)))
    return sorted(found)


def hits(root):
    """Every stand-in in the tree at `root`, as sorted (path, text) pairs."""
    found = set()
    for path, rel in sources(root):
        name = rel.as_posix()
        local = path.name in LOCAL_FILES or path.name.startswith("pending_")
        # Folders inside the repository only: a checkout under ~/src or a
        # folder named target must not change the answer.
        if path.suffix == ".rs" and local and "src" in rel.parts:
            found.add((name, ""))
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        for line in text.splitlines():
            if PHRASES.search(DIFFERENCE_ID.sub("", line)):
                found.add((name, line.strip()))
    return sorted(found)


def load_allow(path=ALLOW):
    with open(path, encoding="utf-8") as fh:
        entries = json.load(fh)
    for e in entries:
        for key in ("path", "text", "left", "reason", "item"):
            if key not in e:
                raise SystemExit(f"{path}: entry without '{key}': {e}")
        if not e["reason"].strip():
            raise SystemExit(f"{path}: entry without a reason: {e}")
    return entries


def compare(found, allow):
    """(new, stale): hits the list lacks, and entries no hit matches."""
    listed = {(e["path"], e["text"]) for e in allow}
    present = set(found)
    new = [h for h in found if h not in listed]
    stale = [e for e in allow if (e["path"], e["text"]) not in present]
    return new, stale


def left(found, allow):
    """The hits that are stand-ins still to remove (`"left": true`), not the
    test fakes and notes that only use the word."""
    keep = {(e["path"], e["text"]) for e in allow if e["left"]}
    return [h for h in found if h in keep]


def describe(path, text):
    return f"{path} (whole file)" if not text else f"{path}: {text}"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="fail on new or stale entries")
    mode.add_argument("--count", action="store_true", help="print how many are left")
    parser.add_argument("--root", type=Path, default=ROOT, help=argparse.SUPPRESS)
    parser.add_argument("--allow", type=Path, default=ALLOW, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    found = hits(args.root)
    allow = load_allow(args.allow)
    if args.count:
        print(len(left(found, allow)))
        return 0
    new, stale = compare(found, allow)
    reasons = {(e["path"], e["text"]): e for e in allow}
    if not args.check:
        print(f"{len(left(found, allow))} stand-ins left, {len(found)} hits in all.")
        for h in found:
            e = reasons.get(h)
            why = (f"  [{e['item']}{'' if e['left'] else ', not a stand-in'}] {e['reason']}"
                   if e else "  NOT LISTED")
            print(f"- {describe(*h)}\n{why}")
    for h in new:
        print(f"::error::New stand-in, not in tools/ci/stand-ins-allow.json: {describe(*h)}")
    for e in stale:
        print(f"::error::Listed stand-in is gone; remove it from the allow-list: "
              f"{describe(e['path'], e['text'])}")
    if args.check and (new or stale):
        print(f"{len(new)} new, {len(stale)} stale. Remove the stand-in, or list it with a "
              f"reason and the item that will remove it.")
        return 1
    if args.check:
        print(f"OK: {len(left(found, allow))} stand-ins left, every hit listed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
