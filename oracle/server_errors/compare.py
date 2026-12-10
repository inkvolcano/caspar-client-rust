#!/usr/bin/env python3
"""Compare the Rust window's server_errors capture with the C++ one.

    compare.py CPP_TRANSCRIPT RUST_TRANSCRIPT DIFFERENCES

Both captures are split into steps (`== ` lines); within a step lines are
compared as multisets, since the order two things appear in on screen is not
something either window promises. A block is the steps from one `restart` to
the next (one client run).

Two C++ parser bugs make the C++ client name the wrong reply, and the port
fixes both on purpose (docs/known-issues-in-cpp-client.md):

- issue 2: after a one-line failure the C++ client never clears its reply
  buffer, so every later reply - and the Server Status banner - carries the
  first failure's line until a listing resets it. A step whose lines differ
  only in which failure line of the same code is shown is counted as
  "stale reply line (issue 2)" and not as a difference.
- issue 1: after a 400 the C++ client hears nothing more from the server for
  the rest of the run. Once the C++ side has shown a 400 in a block, the Rust
  side's further reply lines in that block are counted as "deaf after 400
  (issue 1)".

DIFFERENCES excuses other lines: each entry is

    <id> cpp-only|rust-only[:FAULTS] <regular expression>

and drops the matching lines from that side's step before the comparison.
With :FAULTS the entry applies only while exactly those faults are set
(`fault` steps since the last `fault reset`, as `TARGET_KIND` joined by `+`,
for example `cpp-only:VERSION_501`).
Prints a summary and every remaining difference; exits 1 if there is any.
"""
import collections
import re
import sys

REPLY = re.compile(r"^(log: \[D\] Received message from [^:]+:[^:]+: |ui[+-] text: )([45]\d\d)\b")


def steps(path):
    out, current = [], None
    with open(path, encoding="utf-8") as f:
        for line in f.read().splitlines():
            if line.startswith("== "):
                current = [line, []]
                out.append(current)
            elif current is not None:
                current[1].append(line)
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


def shape(lines):
    """Failure lines reduced to their surface and code. A banner that swaps
    one failure line for another of the same code (`ui-` and `ui+`) counts
    as unchanged: the C++ one keeps its first line (issue 2)."""
    out = collections.Counter()
    for line in lines:
        m = REPLY.match(line)
        out[(m.group(1)[:3], m.group(2)) if m else line] += 1
    for key in list(out):
        if isinstance(key, tuple) and key[0] == "ui+":
            code = key[1]
            swapped = min(out[("ui+", code)], out[("ui-", code)])
            out[("ui+", code)] -= swapped
            out[("ui-", code)] -= swapped
    return +out


def main():
    cpp, rust, excuses = steps(sys.argv[1]), steps(sys.argv[2]), rules(sys.argv[3])
    if [s[0] for s in cpp] != [s[0] for s in rust]:
        print("the two captures played different steps")
        return 1
    used = set()
    counts = collections.Counter()
    failures = []
    deaf = False
    seen = set()
    faults = {}
    for number, ((head, c), (_, r)) in enumerate(zip(cpp, rust), 1):
        if head.startswith("== fault "):
            target, _, kind = head[len("== fault "):].partition(" ")
            if target == "reset":
                faults = {}
            elif kind == "ok":
                faults.pop(target, None)
            else:
                faults[target] = kind
        label = "+".join("%s_%s" % item for item in faults.items())
        if head == "== restart":
            deaf = False
            seen = set()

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

        c_kept, r_kept = keep(c, "cpp-only"), keep(r, "rust-only")
        if collections.Counter(c_kept) == collections.Counter(r_kept):
            counts["same"] += 1
        elif not shape(r_kept) - shape(c_kept) and all(
                isinstance(k, tuple) and k[0] == "log" and (l in seen or c_kept.count(l) > 1)
                for k in shape(c_kept) - shape(r_kept)
                for l in c_kept if REPLY.match(l) and REPLY.match(l).group(2) == k[1]):
            # The same failures named differently, and answered replies
            # logged as the failure before them.
            counts["stale reply line (issue 2)"] += 1
        elif (deaf or any("400 ERROR" in l for l in c_kept)) and \
                collections.Counter(l for l in c_kept if not REPLY.match(l)) == \
                collections.Counter(l for l in r_kept if not REPLY.match(l)) and \
                not collections.Counter(l for l in c_kept if REPLY.match(l)) - \
                collections.Counter(l for l in r_kept if REPLY.match(l)):
            counts["deaf after 400 (issue 1)"] += 1
        else:
            failures.append((number, head, c_kept, r_kept))
        if any("400 ERROR" in line for line in c):
            deaf = True
        seen.update(l for l in c if REPLY.match(l))
    for (number, head, c_kept, r_kept) in failures:
        print("step %d %s" % (number, head))
        cc, rc = collections.Counter(c_kept), collections.Counter(r_kept)
        for line in sorted((cc - rc).elements()):
            print("  C++ only:  " + line)
        for line in sorted((rc - cc).elements()):
            print("  Rust only: " + line)
    unused = sorted(set(i for i, _, _ in excuses) - used)
    if unused:
        print("excuses never used: " + ", ".join(unused))
    print("%d steps: %s, %d differ" % (len(cpp), ", ".join("%d %s" % (n, k) for k, n in sorted(counts.items())),
                                       len(failures)))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
