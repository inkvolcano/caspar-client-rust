#!/usr/bin/env python3
"""Checks that the user manual and the change list in docs/user/ say what the
C++ client's own copies say, apart from the marked Rust notes (item 416).

    python3 -I tools/ci/manual-parity.py <casparcg-client checkout>

The checkout must be at docs/user/ORIGINAL_COMMIT. In docs/user/*.html:

    <!--rust-->...<!--/rust-->   text only the Rust client's copy has; one that
                                 starts a line and ends one takes that line
                                 end with it
    <!--cpp:...-->               C++ text the Rust note next to it replaces

Removing every Rust block and putting every C++ text back must give the C++
file byte for byte. CHANGES.md is compared without its "## The Rust Client"
section. When the C++ manual changes, port the change, keep the notes, and
move docs/user/ORIGINAL_COMMIT (and docs/text-audits.ORIGINAL_COMMIT, which
the CI job checks out) to the new commit.
"""
import difflib
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
USER = os.path.join(ROOT, "docs", "user")
# A note on lines of its own takes its line end with it.
RUST = re.compile(r"^<!--rust-->.*?<!--/rust-->\n|<!--rust-->.*?<!--/rust-->", re.S | re.M)
CPP = re.compile(r"<!--cpp:(.*?)-->", re.S)
MD_SECTION = "## The Rust Client\n"


def as_cpp_html(text):
    """The Rust copy with its notes taken out: what the C++ copy should be."""
    if text.count("<!--rust-->") != text.count("<!--/rust-->"):
        raise ValueError("unbalanced <!--rust--> markers")
    out = RUST.sub("", text)
    if "<!--rust-->" in out or "<!--/rust-->" in out:
        raise ValueError("nested or stray <!--rust--> markers")
    return CPP.sub(lambda m: m.group(1), out)


def as_cpp_md(text):
    start = text.find(MD_SECTION)
    if start < 0:
        return text
    end = text.find("\n## ", start + len(MD_SECTION))
    return text[:start] + (text[end + 1:] if end >= 0 else "")


def read(path):
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


def main():
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    client = sys.argv[1]
    pin = read(os.path.join(USER, "ORIGINAL_COMMIT")).strip()
    head = subprocess.run(["git", "-C", client, "rev-parse", "HEAD"],
                          capture_output=True, text=True).stdout.strip()
    if head and head != pin:
        print(f"the checkout is at {head}, docs/user/ORIGINAL_COMMIT is {pin}", file=sys.stderr)
        return 2
    failed = False
    for name, convert in [("MANUAL.html", as_cpp_html), ("CHANGES.html", as_cpp_html), ("CHANGES.md", as_cpp_md)]:
        ours = read(os.path.join(USER, name))
        theirs = read(os.path.join(client, name))
        try:
            mine = convert(ours)
        except ValueError as e:
            print(f"{name}: {e}")
            failed = True
            continue
        if mine == theirs:
            notes = ours.count("<!--rust-->") if name.endswith(".html") else int(MD_SECTION in ours)
            print(f"{name}: same as the C++ copy apart from {notes} Rust note(s)")
            continue
        failed = True
        print(f"{name}: differs from the C++ copy outside the Rust notes:")
        sys.stdout.writelines(difflib.unified_diff(
            theirs.splitlines(True), mine.splitlines(True),
            f"casparcg-client/{name}", f"docs/user/{name} without Rust notes", n=1))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
