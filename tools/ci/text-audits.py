#!/usr/bin/env python3
"""Re-runs the two text audits against the pinned original and fails when a
string or log line that docs/strings.md or docs/log-messages.md shows as
ported has gone missing again (item 255).

    python3 -I tools/ci/text-audits.py <casparcg-client checkout> [--write] [--summary FILE]

The checkout must be at the commit in docs/text-audits.ORIGINAL_COMMIT (the CI
job checks that one out), so the C++ file and line of every row stay the same
and rows can be compared one by one.

A row regresses when its status drops a rank:

    strings: exact, mnemonic, format, fragments, not shown  >  case  >  similar  >  missing, not ported
    log:     ported  >  level X  >  text only  >  missing

A row that got better, or a C++ row the committed doc does not have, is
reported but never fails the job: the doc is then stale, and --write
regenerates both docs (commit them with the change that ported the text).
Rust file and line numbers are not compared; they move with every edit.
"""
import argparse
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PIN = os.path.join(ROOT, "docs", "text-audits.ORIGINAL_COMMIT")

STRING_RANK = {
    "exact": 3, "mnemonic": 3, "format": 3, "fragments": 3, "not shown": 3,
    "case": 2, "similar": 1, "missing": 0, "not ported": 0,
}


def log_rank(status):
    if status == "ported":
        return 3
    if status.startswith("level "):
        return 2
    if status == "text only":
        return 1
    if status == "missing":
        return 0
    return None  # "too short to find": not comparable


def cells(line):
    # Split a markdown table row on unescaped pipes.
    parts = re.split(r"(?<!\\)\|", line.strip())
    return [p.strip() for p in parts[1:-1]]


def string_rows(text):
    """(file, line, text) -> status, from the "Every string" tables."""
    rows = {}
    current = None
    for line in text.splitlines():
        m = re.match(r"<details><summary><code>([^<]+)</code>", line)
        if m:
            current = m.group(1)
            continue
        if current and line.startswith("| ") and not line.startswith("| Line "):
            c = cells(line)
            if len(c) == 5 and c[0].isdigit():
                rows[(current, c[0], c[2])] = c[3]
    return rows


def log_rows(text):
    """(dir/file:line, text) -> status."""
    rows = {}
    current = None
    for line in text.splitlines():
        if line.startswith("## "):
            current = line[3:].strip()
            continue
        if current and line.startswith("| ") and not line.startswith(("| Where ", "| Status ")):
            c = cells(line)
            if len(c) == 5:
                rows[(f"{current}/{c[0]}", c[2])] = c[3]
    return rows


def compare(name, old, new, rank):
    regressed, improved, added = [], [], []
    for key, status in new.items():
        if key not in old:
            added.append((key, status))
            continue
        a, b = rank(old[key]), rank(status)
        if a is None or b is None:
            continue
        if b < a:
            regressed.append((key, old[key], status))
        elif b > a:
            improved.append((key, old[key], status))
    gone = [k for k in old if k not in new]
    return regressed, improved, added, gone


def run(tool, client):
    out = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "tools", tool), client, *([ROOT] if tool == "strings-audit.py" else [])],
                         check=True, capture_output=True, text=True, cwd=ROOT)
    return out.stdout


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("client")
    ap.add_argument("--write", action="store_true", help="regenerate docs/strings.md and docs/log-messages.md")
    ap.add_argument("--summary", help="append a markdown report here (e.g. $GITHUB_STEP_SUMMARY)")
    args = ap.parse_args()

    pin = open(PIN).read().strip()
    head = subprocess.run(["git", "-C", args.client, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    if head != pin:
        sys.exit(f"{args.client} is at {head or '(not a git checkout)'}, the docs are pinned to {pin} "
                 f"(docs/text-audits.ORIGINAL_COMMIT): check that commit out, or move the pin and run --write")

    audits = [
        ("strings", "strings-audit.py", "docs/strings.md", string_rows, lambda s: STRING_RANK.get(s)),
        ("log", "log-audit.py", "docs/log-messages.md", log_rows, log_rank),
    ]
    report = ["### Text audits against casparcg-client " + pin[:10], ""]
    failed = False
    for name, tool, doc, parse, rank in audits:
        fresh = run(tool, args.client)
        path = os.path.join(ROOT, doc)
        committed = open(path, encoding="utf-8").read()
        regressed, improved, added, gone = compare(name, parse(committed), parse(fresh), rank)
        report.append(f"**{doc}**: {len(regressed)} regressed, {len(improved)} improved, "
                      f"{len(added)} new C++ rows, {len(gone)} rows gone.")
        report.append("")
        if regressed:
            failed = True
            report.append("| C++ | Text | Was | Now |")
            report.append("|---|---|---|---|")
            for key, was, now in regressed:
                where = f"{key[0]}:{key[1]}" if name == "strings" else key[0]
                report.append(f"| `{where}` | {key[-1]} | {was} | **{now}** |")
            report.append("")
        if improved or added or gone:
            report.append(f"The committed {doc} is stale: run `python3 tools/ci/text-audits.py <client> --write`.")
            report.append("")
        if args.write:
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(fresh)
    # Every & mnemonic of the C++ client is still answered in Rust (item 422).
    mnemonics = [sys.executable, "-I", os.path.join(ROOT, "tools", "mnemonic-audit.py"), args.client]
    if args.write:
        with open(os.path.join(ROOT, "docs", "parity", "mnemonics.md"), "w", encoding="utf-8") as fh:
            fh.write(subprocess.run(mnemonics, capture_output=True, text=True, check=True).stdout)
    checked = subprocess.run(mnemonics + ["--check"], capture_output=True, text=True)
    report.append("**docs/parity/mnemonics.md**: " + ("up to date." if checked.returncode == 0 else
                                                      "out of date or a mnemonic is missing: "
                                                      + checked.stderr.strip().replace("\n", "; ")))
    report.append("")
    failed = failed or checked.returncode != 0
    text = "\n".join(report) + "\n"
    print(text)
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as fh:
            fh.write(text)
    if failed and not args.write:
        print("A string or log line that was ported has gone missing (see above). Restore it, or, if the change "
              "is deliberate, write it in the crate's DIFFERENCES.md and regenerate the docs with --write.",
              file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
