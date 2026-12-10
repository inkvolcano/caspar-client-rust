#!/usr/bin/env python3
"""Fail when cargo-mutants missed a mutant that is not a known survivor.

Usage: check-missed.py MUTANTS_OUT_DIR

Known survivors are listed in tools/mutants/known-survivors*.txt, one per
line, as cargo-mutants names them but without the line and column
("crates/x/src/a.rs: replace > with >= in f"), each under a # comment that
says why it is left. Lines and columns are left out so that the list does
not go stale when code above a survivor moves.
"""

import pathlib
import re
import sys

POSITION = re.compile(r"^([^:]+):\d+:\d+: ")


def key(name: str) -> str:
    return POSITION.sub(r"\1: ", name.strip())


def main() -> int:
    out = pathlib.Path(sys.argv[1])
    missed_file = out / "missed.txt"
    if not missed_file.exists():
        missed_file = out / "mutants.out" / "missed.txt"
    missed = [line for line in missed_file.read_text().splitlines() if line.strip()]
    here = pathlib.Path(__file__).resolve().parent
    known = set()
    for path in sorted(here.glob("known-survivors*.txt")):
        for line in path.read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                known.add(key(line))
    new = [name for name in missed if key(name) not in known]
    print(f"{len(missed)} missed, {len(missed) - len(new)} of them known survivors")
    for name in new:
        print(f"NEW SURVIVOR  {name}")
    if new:
        print(
            "\nAdd a test that fails with each mutant applied, or, when it cannot"
            "\nchange behaviour, list it in tools/mutants/known-survivors.txt with"
            "\nthe reason (docs/mutants.md)."
        )
    return 1 if new else 0


if __name__ == "__main__":
    sys.exit(main())
