#!/usr/bin/env python3
"""The playout-window matrix as Markdown, from two transcripts.

    report.py CPP_TRANSCRIPT RUST_TRANSCRIPT > report.md

Splits the transcripts (capture.py output for playout_window.scenario) by
source (keys, GPI, OSC) and row, and prints, for every item type and action,
whether the Rust window sent the same lines as the C++ client, then the
timing rows, then what the C++ client sends for each action from the keys.
docs/parity/playout-window.md embeds this output.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from make_fixture import ORDER, FIXTURES, timing_rows  # noqa: E402

SOURCES = ["keys", "GPI", "OSC"]
SHORT = {"Stop": "Stop", "Play": "Play", "Load": "Load", "Pause / Resume": "Pause", "Next": "Next",
         "Update": "Upd", "Invoke": "Inv", "Preview": "Prev", "Clear": "Clr",
         "Clear Video Layer": "ClrVL", "Clear Channel": "ClrCh", "Play Now": "Now"}
COLUMNS = list(dict.fromkeys(ORDER))


def parse(path):
    steps = []
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("== "):
            steps.append((line[3:], []))
        elif steps:
            steps[-1][1].append(line)
    return steps


def top_level_types():
    xml = open(os.path.join(FIXTURES, "playout_window.xml"), encoding="utf-8").read()
    return re.findall(r"\n    <item>\n        <type>(\w+)</type>", xml)


def split(steps, rows):
    """{(source, row): [(step, lines)]} and the timing steps."""
    cells, timing = {}, []
    source = -1
    row = None
    for step, lines in steps:
        if step.startswith("select "):
            row = int(step.split()[1])
            if row == 0:
                source += 1
            if row >= rows:
                source = len(SOURCES)
        if source >= len(SOURCES):
            timing.append((step, lines))
        elif row is not None and not step.startswith("select "):
            cells.setdefault((source, row), []).append((step, lines))
    return cells, timing


def by_action(steps):
    """The steps of one row, grouped by action (ORDER, Pause twice)."""
    out = {}
    for action, (step, lines) in zip(ORDER, steps):
        out.setdefault(action, []).extend(lines)
    return out


def main():
    cpp, rust = parse(sys.argv[1]), parse(sys.argv[2])
    types = top_level_types()
    rows = len(types) - len(timing_rows())
    matrix_types = types[:rows]
    cpp_cells, cpp_timing = split(cpp, rows)
    rust_cells, rust_timing = split(rust, rows)

    same = differ = 0
    out = []
    differences = []
    for source, name in enumerate(SOURCES):
        out.append("### From %s\n" % name)
        out.append("| Item | " + " | ".join(SHORT[a] for a in COLUMNS) + " |")
        out.append("|---|" + "---|" * len(COLUMNS))
        for row, kind in enumerate(matrix_types):
            c = by_action(cpp_cells.get((source, row), []))
            r = by_action(rust_cells.get((source, row), []))
            marks = []
            for action in COLUMNS:
                cl, rl = c.get(action, []), r.get(action, [])
                if cl == rl:
                    same += 1
                    marks.append("=" if cl else "·")
                else:
                    differ += 1
                    marks.append("**≠**")
                    differences.append((name, kind, action, cl, rl))
            out.append("| %s | %s |" % (kind, " | ".join(marks)))
        out.append("")

    timing_same = [s for s, _ in cpp_timing] == [s for s, _ in rust_timing] and \
        all(a == b for (_, a), (_, b) in zip(cpp_timing, rust_timing))

    head = ["%d cells (item type × action × source): %d the same, %d different." % (same + differ, same, differ),
            "",
            "`=` the same lines, `·` both sent nothing, **≠** different (listed below).",
            ""]
    print("\n".join(head + out))
    print("### Differences\n")
    if not differences:
        print("None.\n")
    for name, kind, action, cl, rl in differences:
        print("- %s, %s, %s: C++ `%s`, Rust `%s`" % (
            name, kind, action, " / ".join(cl) or "(nothing)", " / ".join(rl) or "(nothing)"))
    print()
    print("### Timing rows (keys, times from the key press, nearest 100 ms)\n")
    print("Same as the C++ client: %s.\n" % ("yes" if timing_same else "**no**"))
    print("```")
    for step, lines in cpp_timing:
        print("== " + step)
        for line in lines:
            print(line)
    print("```")
    if not timing_same:
        print("\nRust:\n\n```")
        for step, lines in rust_timing:
            print("== " + step)
            for line in lines:
                print(line)
        print("```")
    print()
    print("### What the C++ client sends, from the keys\n")
    print("<details><summary>Every item type and action</summary>\n")
    for row, kind in enumerate(matrix_types):
        c = by_action(cpp_cells.get((0, row), []))
        print("**%s**\n" % kind)
        for action in COLUMNS:
            lines = c.get(action, [])
            print("- %s: %s" % (action, " / ".join("`%s`" % l for l in lines) if lines else "nothing"))
        print()
    print("</details>")


if __name__ == "__main__":
    main()
