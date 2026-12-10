#!/usr/bin/env python3
"""Compare the Rust window's server_errors capture with the C++ one.

    compare.py CPP_TRANSCRIPT RUST_TRANSCRIPT DIFFERENCES
    compare.py --same FIRST SECOND     (do two C++ captures agree?)

Both captures are split into client runs (from one `restart` to the next).
Within a run:

- every line that is not about a reply (the AMCP lines sent, windows and
  message boxes, warnings, other texts) is compared as a multiset: the order
  two things appear in is not something either window promises, and a reply
  that comes in late lands in the next step;
- the first failure the Server Status line shows (`ui+ text: 4xx/5xx ...`)
  is compared exactly: the C++ client has read every reply correctly until
  then (by code only when several listings are refused at once, since they
  all arrive within one step);
- after that, reply lines (`Received message` log lines and the failure
  line) are compared by surface and code only. Two C++ parser bugs the port
  fixes on purpose (docs/known-issues-in-cpp-client.md) make the C++ client
  name later replies wrongly: after a one-line failure it shows and logs
  every later reply with the first failure's line until a listing resets it
  (issue 2), and after a 400 it hears nothing more from the server (issue 1;
  the Rust side may then show more codes, never others). How often a reply
  is logged again depends on the refresh timers, so repeats count once.

DIFFERENCES excuses other lines: each entry is

    <id> cpp-only|rust-only[:FAULTS] <regular expression>

and drops the matching lines from that side before the comparison. With
:FAULTS the entry applies only to runs started while exactly those faults were
set (`TARGET_KIND` joined by `+` in the order set, e.g. `cpp-only:VERSION_501`).
Exits 1 on any other difference, printing it.
"""
import collections
import re
import sys

REPLY = re.compile(r"^(log: \[D\] Received message from [^:]+:[^:]+: |ui[+-] text: )([45]\d\d)\b")
FIRST = re.compile(r"^ui\+ text: [45]\d\d\b")


def runs(path):
    """[(faults label, steps, lines)] per client run."""
    out, faults, current = [], {}, None
    with open(path, encoding="utf-8") as f:
        for line in f.read().splitlines():
            if line.startswith("== "):
                step = line[3:]
                if step == "restart" or current is None:
                    label = "+".join("%s_%s" % item for item in faults.items())
                    current = [label, [], []]
                    out.append(current)
                current[1].append(step)
                if step.startswith("fault "):
                    target, _, kind = step[len("fault "):].partition(" ")
                    if target == "reset":
                        faults = {}
                    elif kind == "ok":
                        faults.pop(target, None)
                    else:
                        faults[target] = kind
            elif current is not None:
                current[2].append(line)
    return out


def rules(path):
    out = []
    with open(path, encoding="utf-8") as f:
        for raw in f:
            line = raw.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            ident, side, pattern = line.split(None, 2)
            out.append((ident, side, re.compile(pattern)))
    return out


def summary(lines):
    """(other lines as a multiset, first failure shown, reply shapes)."""
    other = collections.Counter(l for l in lines if not REPLY.match(l))
    first = next((l for l in lines if FIRST.match(l)), None)
    shapes = set()
    for line in lines:
        m = REPLY.match(line)
        if m:
            shapes.add((m.group(1)[:3], m.group(2)))
    return other, first, shapes


def same_c_and_c(a_path, b_path):
    a, b = runs(a_path), runs(b_path)
    bad = 0
    for number, ((_, steps, x), (_, _, y)) in enumerate(zip(a, b), 1):
        if summary(x) != summary(y):
            bad += 1
            print("run %d (%s) differs" % (number, " / ".join(steps[:3])))
    return 1 if bad or len(a) != len(b) else 0


def main():
    if sys.argv[1] == "--same":
        return same_c_and_c(sys.argv[2], sys.argv[3])
    cpp, rust, excuses = runs(sys.argv[1]), runs(sys.argv[2]), rules(sys.argv[3])
    if [r[1] for r in cpp] != [r[1] for r in rust]:
        print("the two captures played different steps")
        return 1
    used, counts, failures = set(), collections.Counter(), []
    for number, ((label, steps, c), (_, _, r)) in enumerate(zip(cpp, rust), 1):
        def keep(lines, side):
            kept = []
            for line in lines:
                hit = [i for i, s, p in excuses
                       if (s == side or s == "%s:%s" % (side, label)) and p.search(line)]
                if hit:
                    used.add(hit[0])
                else:
                    kept.append(line)
            return kept

        c_other, c_first, c_shapes = summary(keep(c, "cpp-only"))
        r_other, r_first, r_shapes = summary(keep(r, "rust-only"))
        deaf = any("400 ERROR" in line for line in c)
        problems = []
        if c_other != r_other:
            problems += ["  C++ only:  " + l for l in sorted((c_other - r_other).elements())]
            problems += ["  Rust only: " + l for l in sorted((r_other - c_other).elements())]
        # With every listing refused at once the line goes through them all in
        # one frame, and the C++ one shows the first (issue 2): code only.
        if "+" in label and c_first and r_first:
            c_first, r_first = REPLY.match(c_first).group(2), REPLY.match(r_first).group(2)
        if c_first != r_first:
            problems.append("  first failure shown: C++ %r, Rust %r" % (c_first, r_first))
        if c_shapes != r_shapes and not (deaf and c_shapes <= r_shapes):
            problems.append("  reply codes: C++ %s, Rust %s" % (sorted(c_shapes), sorted(r_shapes)))
        if problems:
            failures.append(("run %d (%s)" % (number, " / ".join(steps[:8])), problems))
        else:
            counts["deaf after 400 (issue 1)" if deaf and c_shapes != r_shapes else "same"] += 1
    for head, problems in failures:
        print(head)
        print("\n".join(problems))
    unused = sorted(set(i for i, _, _ in excuses) - used)
    if unused:
        print("excuses never used: " + ", ".join(unused))
    print("%d client runs: %s, %d differ" % (
        len(cpp), ", ".join("%d %s" % (n, k) for k, n in sorted(counts.items())), len(failures)))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
