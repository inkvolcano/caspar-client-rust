#!/usr/bin/env python3
"""Writes the command x state table of docs/parity/commands.md.

    report.py GOLDEN RUST > table.md

GOLDEN is crates/caspar-client/tests/fixtures/command_states.transcript (the
C++ client), RUST the transcript the Rust run wrote (COMMAND_STATES_OUT=FILE
when running crates/caspar-client/tests/e2e/command_states.rs). Each cell is
`=` (the same), `= f` (the same but for where the keyboard focus ends up),
`off` (the entry is greyed out in both) or `DIFF`.
"""

import sys

STATES = [("none", "nothing selected"), ("one", "one row"), ("many", "three rows"),
          ("onair", "on air"), ("locked", "locked"), ("noservers", "no servers")]


def blocks(path):
    out = {}
    for block in open(path, encoding="utf-8").read().split("\n\n"):
        lines = [l for l in block.strip().splitlines() if not l.startswith("#")]
        if lines and lines[0].startswith("== "):
            state, _, command = lines[0][3:].partition(" | ")
            out[(state, command)] = lines[1:]
    return out


def summary(lines):
    """What the C++ client did, in a few words."""
    kinds = []
    for line in lines:
        key, _, value = line.partition(": ")
        key = key.split(" ")[0]
        if key == "focus":
            continue
        if key == "enabled":
            return "greyed out"
        word = {
            "modal": "opens " + value.split(" | ")[0],
            "window": "opens " + value,
            "amcp": "AMCP",
            "status": "status message",
            "xml": "rundown changes",
            "tabs": "tabs change",
            "used": "rows marked",
            "compact": "compact rows",
            "selected": "selection moves",
            "db": "settings change",
            "checked": "tick " + value,
            "title": "title changes",
            "fullscreen": "full screen " + value,
            "quit": "quits",
        }.get(key, key)
        if word not in kinds:
            kinds.append(word)
    return ", ".join(kinds) if kinds else "nothing"


def main():
    golden, rust = blocks(sys.argv[1]), blocks(sys.argv[2])
    commands = []
    for _, command in golden:
        if command not in commands:
            commands.append(command)
    print("| Command | C++ (one row selected) | " + " | ".join(n for _, n in STATES) + " |")
    print("|---|---|" + "---|" * len(STATES))
    counts = {}
    for command in commands:
        cells = []
        for state, _ in STATES:
            want = golden.get((state, command))
            got = rust.get((state, command))
            if got is None:
                cell = "not run"
            elif want == got:
                cell = "off" if want and want[0] == "enabled: no" else "="
            else:
                strip = lambda ls: [l for l in ls if not l.startswith("focus:")]
                cell = "= f" if strip(want) == strip(got) else "DIFF"
            counts[cell] = counts.get(cell, 0) + 1
            cells.append(cell)
        name = command.replace("keys:", "key ").replace(">", " > ").replace("|", "\\|")
        print(f"| {name} | {summary(golden.get(('one', command), []))} | " + " | ".join(cells) + " |")
    print()
    print("Cells: " + ", ".join(f"{n} `{c}`" for c, n in sorted(counts.items())))


if __name__ == "__main__":
    main()
