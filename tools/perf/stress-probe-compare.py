#!/usr/bin/env python3
"""Items 287-289: compares what the C++ client and the Rust window find on
the stress show, from oracle/stress_probe (C++) and `stress_show --probe`
(Rust):

    python3 tools/perf/stress-probe-compare.py cpp-probe.txt rust-probe.txt

The C++ client opens nine of the ten rundowns (ten take more memory than a
16 GB runner has: about 1.3 GB a tab), so the Rust lists are cut to the
rundowns the C++ one had before they are compared. Every search's hits, and
Find All's rows, must be the same rows in the same order; the counts in the
summaries follow from that. Prints the timings side by side.
"""
import re
import sys


def sections(path):
    """{heading: [rows]} in file order; a heading is a line that does not
    start with two spaces."""
    out = {}
    heading = None
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("  "):
            out[heading][1].append(line[2:])
        else:
            key = line.split(":")[0]
            if key.startswith("tabs "):
                key = "tabs"
            heading = key
            out[key] = (line, [])
    return out


def name(tab):
    return re.sub(r"\.xml$", "", tab.strip().rstrip("*").strip())


# What only the C++ probe measures (the Rust auto-save is timed by the
# stress_show autosave phase instead).
CPP_ONLY = {"autosave tick"}


def by_rundown(rows):
    """The rows of each rundown, in their order, by rundown."""
    out = {}
    for row in rows:
        out.setdefault(row[0], []).append(row)
    return out


def order(rows):
    """The rundowns in the order the rows list them."""
    seen = []
    for row in rows:
        if row[0] not in seen:
            seen.append(row[0])
    return seen


def main():
    cpp, rust = sections(sys.argv[1]), sections(sys.argv[2])
    tabs = None
    failed = 0
    for key, (cline, crows) in cpp.items():
        if key not in rust:
            if key in CPP_ONLY:
                print(f"C++ only: {cline}")
                continue
            print(f"MISSING in Rust: {key}")
            failed += 1
            continue
        rline, rrows = rust[key]
        if key.startswith("search") or key.startswith("find"):
            cnorm = [tuple([name(r.split("\t")[0])] + r.split("\t")[1:]) for r in crows]
            have = {row[0] for row in cnorm}
            tabs = tabs or have
            rnorm = [tuple([name(r.split("\t")[0])] + r.split("\t")[1:]) for r in rrows]
            rnorm = [row for row in rnorm if row[0] in have or not have]
            same = cnorm == rnorm
            verdict = "same" if same else "DIFFERENT"
            if not same and key.startswith("find") and by_rundown(cnorm) == by_rundown(rnorm):
                # Find All lists rundown by rundown; the C++ dialog's
                # rundown order follows QObject child order, which raise()
                # changes on every tab switch (docs/performance-stress.md).
                same = True
                verdict = ("same rows in each rundown, rundowns in another order: C++ "
                           + " ".join(order(cnorm)) + ", Rust " + " ".join(order(rnorm)))
            failed += not same
            print(f"{verdict}: {key} ({len(cnorm)} C++ rows, {len(rnorm)} Rust rows in those rundowns)")
            if not same:
                for i, (a, b) in enumerate(zip(cnorm, rnorm)):
                    if a != b:
                        print(f"  first difference at row {i}:\n    C++  {a}\n    Rust {b}")
                        break
        print(f"    C++:  {cline}")
        print(f"    Rust: {rline}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
