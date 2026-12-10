#!/usr/bin/env python3
"""Item 323: no blocking calls on the UI thread, checked by CI.

caspar-ui and the panel crates run on the window's thread. Each of them has a
clippy.toml whose `disallowed-methods` list names the calls that can wait (DNS,
thread joins, child processes, channel receives, block_on, blocking sockets,
native modal dialogs, other crates' waiting calls). The CI clippy job runs
with -D warnings, so a new call fails there. This script keeps that list in
place:

- every UI crate (caspar-ui, caspar-panel-*) has a clippy.toml,
- all of them are the same file (caspar-ui's is the master copy),
- every `#[allow(clippy::disallowed_methods ...)]` gives a `reason = "..."`.

Usage: python3 tools/ci/ui-thread-calls.py [--sync]
--sync copies caspar-ui's clippy.toml over the panel crates' copies.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
MASTER = ROOT / "crates" / "caspar-ui" / "clippy.toml"
ALLOW = re.compile(r"#!?\[allow\(\s*clippy::disallowed_methods\s*(?P<rest>[^\]]*)\]", re.S)


def ui_crates():
    yield ROOT / "crates" / "caspar-ui"
    yield from sorted((ROOT / "crates").glob("caspar-panel-*"))


def main():
    sync = "--sync" in sys.argv
    errors = []
    if not MASTER.exists():
        print(f"error: {MASTER.relative_to(ROOT)} is missing")
        return 1
    master = MASTER.read_text(encoding="utf-8")
    if "disallowed-methods" not in master:
        errors.append(f"{MASTER.relative_to(ROOT)} has no disallowed-methods list")
    for crate in ui_crates():
        if not (crate / "Cargo.toml").exists():
            continue
        toml = crate / "clippy.toml"
        rel = toml.relative_to(ROOT).as_posix()
        if sync and toml != MASTER:
            toml.write_text(master, encoding="utf-8")
        if not toml.exists():
            errors.append(f"{rel} is missing (copy crates/caspar-ui/clippy.toml)")
        elif toml.read_text(encoding="utf-8") != master:
            errors.append(f"{rel} differs from crates/caspar-ui/clippy.toml (run with --sync)")
        for path in sorted(crate.rglob("*.rs")):
            if "target" in path.parts:
                continue
            text = path.read_text(encoding="utf-8")
            for m in ALLOW.finditer(text):
                if "reason" not in m.group("rest"):
                    line = text.count("\n", 0, m.start()) + 1
                    errors.append(
                        f"{path.relative_to(ROOT).as_posix()}:{line}: "
                        "#[allow(clippy::disallowed_methods)] needs a reason = \"...\""
                    )
    for e in errors:
        print(f"error: {e}")
    if errors:
        return 1
    print("ok: every UI crate refuses the blocking calls, every allow says why")
    return 0


if __name__ == "__main__":
    sys.exit(main())
