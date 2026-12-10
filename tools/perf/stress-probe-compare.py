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
            heading = key
            out[key] = (line, [])
    return out


def name(tab):
    return re.sub(r"\.xml$", "", tab.strip().rstrip("*").strip())


def main():
    cpp, rust = sections(sys.argv[1]), sections(sys.argv[2])
    tabs = None
    failed = 0
    for key, (cline, crows) in cpp.items():
        if key not in rust:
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
            failed += not same
            print(f"{'same' if same else 'DIFFERENT'}: {key} ({len(cnorm)} C++ rows, {len(rnorm)} Rust rows in those rundowns)")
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
