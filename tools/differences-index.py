#!/usr/bin/env python3
"""Every deliberate difference has a test (work item 219).

Reads every entry (top-level "- " bullet) of crates/*/DIFFERENCES.md and finds
the tests that name it. An entry carries its id as an HTML comment, anywhere in
its text:

    - **Disconnect cancels a pending reconnect.** ... <!-- difference: amcp/disconnect-cancels-reconnect -->

and a test names it with the same words in a comment just above (or inside)
the test function:

    // difference: amcp/disconnect-cancels-reconnect
    #[test]
    fn disconnect_cancels_pending_reconnect() { ... }

One test may name several entries, and an entry may have several tests.

Sections that hold no behaviour (method-parity member lists, stand-ins to move,
work left for other layers or done by them, notes on the oracle) are listed but need no test;
see NO_TEST_SECTIONS. A single entry that cannot be tested in CI says why in
its comment: `<!-- difference: screens/wayland (no test: reason) -->`.

    python3 tools/differences-index.py            # writes docs/differences-index.md
    python3 tools/differences-index.py --check    # also exits 1 on any gap
    python3 tools/differences-index.py --assign   # gives new entries an id
    python3 tools/differences-index.py --gaps     # lists entries with no test
    python3 tools/differences-index.py --check --allow-gaps   # ids, refs and index only
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INDEX = ROOT / "docs" / "differences-index.md"

# Headings whose entries describe no behaviour of this crate, so need no test.
NO_TEST_SECTIONS = re.compile(
    r"method parity|stand-ins|to move at merge|left (for|to)|done by|not in this crate|"
    r"not ported|^oracle$|^the oracle$|fidelity checks|kept for now, to be closed",
    re.I,
)

ID_RE = re.compile(r"<!--\s*difference:\s*([a-z0-9-]+/[a-z0-9-]+)\s*(?:\(no test:\s*(.*?)\))?\s*-->", re.S)
REF_RE = re.compile(r"difference:\s*([a-z0-9-]+/[a-z0-9-]+)")
FN_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)")
SCAN_DIRS = ["crates", "tests", "xtask", "fuzz", "tools"]


@dataclass
class Entry:
    crate: str
    file: Path
    line: int
    section: str
    text: str
    id: str | None = None
    no_test: str | None = None
    tests: list = field(default_factory=list)

    @property
    def needs_test(self) -> bool:
        return not NO_TEST_SECTIONS.search(self.section) and self.no_test is None

    @property
    def title(self) -> str:
        t = ID_RE.sub("", self.text).strip()
        m = re.match(r"\*\*(.+?)\*\*", t)
        if m:
            t = m.group(1)
        else:
            t = re.split(r"(?<=[.])\s", t, maxsplit=1)[0]
        t = " ".join(t.split())
        return t if len(t) <= 110 else t[:107] + "..."


def short(crate: str) -> str:
    return crate[len("caspar-"):] if crate.startswith("caspar-") else crate


def read_entries() -> list[Entry]:
    entries = []
    for md in sorted((ROOT / "crates").glob("*/DIFFERENCES.md")):
        crate = md.parent.name
        section = ""
        cur: Entry | None = None
        in_code = False
        for n, raw in enumerate(md.read_text(encoding="utf-8").splitlines(), 1):
            if raw.startswith("```"):
                in_code = not in_code
            if in_code:
                continue
            if raw.startswith("#"):
                section = raw.lstrip("#").strip() if raw.startswith("##") else ""
                cur = None
                continue
            if raw.startswith("- "):
                cur = Entry(crate, md, n, section, raw[2:])
                entries.append(cur)
            elif cur and (raw.startswith(" ") or raw.startswith("\t")) and raw.strip():
                cur.text += "\n" + raw
            elif not raw.strip():
                # A blank line ends the bullet unless the next line is indented;
                # an indented continuation after a blank is rare, keep it simple.
                cur = None
            else:
                cur = None
        for e in entries:
            if e.crate != crate:
                continue
            m = ID_RE.search(e.text)
            if m:
                e.id, e.no_test = m.group(1), m.group(2)
                if e.no_test is not None:
                    e.no_test = " ".join(e.no_test.split())
    return entries


def slugify(text: str) -> str:
    t = ID_RE.sub("", text)
    m = re.match(r"\s*\*\*(.+?)\*\*", t)
    t = m.group(1) if m else t
    t = re.sub(r"`[^`]*`", lambda s: s.group(0)[1:-1], t)
    words = re.findall(r"[a-z0-9]+", t.lower())
    stop = {"the", "a", "an", "and", "of", "to", "is", "in", "on", "it", "its", "for", "as", "are", "be", "by", "at", "with", "that", "this", "was", "were"}
    keep = [w for w in words if w not in stop][:6] or words[:6] or ["entry"]
    return "-".join(keep)


def assign(entries: list[Entry]) -> int:
    used = {e.id for e in entries if e.id}
    by_file: dict[Path, list[Entry]] = {}
    for e in entries:
        if not e.id:
            by_file.setdefault(e.file, []).append(e)
    count = 0
    for md, es in by_file.items():
        lines = md.read_text(encoding="utf-8").splitlines(keepends=True)
        for e in es:
            base = f"{short(e.crate)}/{slugify(e.text)}"
            new, i = base, 2
            while new in used:
                new, i = f"{base}-{i}", i + 1
            used.add(new)
            e.id = new
            # The comment goes at the end of the bullet's last line.
            last = e.line - 1 + e.text.count("\n")
            body = lines[last].rstrip("\n")
            lines[last] = f"{body} <!-- difference: {new} -->\n"
            count += 1
        md.write_text("".join(lines), encoding="utf-8")
    return count


def scan_tests(entries: list[Entry]) -> list[str]:
    by_id = {e.id: e for e in entries if e.id}
    problems = []
    for d in SCAN_DIRS:
        for path in sorted((ROOT / d).rglob("*.rs")):
            if "target" in path.parts:
                continue
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            for i, line in enumerate(lines):
                if "difference:" not in line or "<!--" in line:
                    continue
                for ref in REF_RE.findall(line):
                    name = None
                    for j in range(i, min(i + 25, len(lines))):
                        m = FN_RE.match(lines[j])
                        if m:
                            name = m.group(1)
                            break
                    if name is None:
                        for j in range(i, -1, -1):
                            m = FN_RE.match(lines[j])
                            if m:
                                name = m.group(1)
                                break
                    rel = path.relative_to(ROOT).as_posix()
                    if ref not in by_id:
                        problems.append(f"{rel}:{i + 1}: names unknown difference {ref}")
                        continue
                    by_id[ref].tests.append((rel, i + 1, name or "?"))
    return problems


def write_index(entries: list[Entry]) -> str:
    out = [
        "# Deliberate differences and their tests",
        "",
        "Generated by `python3 tools/differences-index.py` from every",
        "`crates/*/DIFFERENCES.md` (work item 219). Each entry carries an id",
        "(`<!-- difference: crate/slug -->` in its text); a test names it with a",
        "`// difference: crate/slug` comment, so a change that undoes a difference,",
        "or makes a new one silently, fails a test that says which entry it broke.",
        "CI runs `python3 -I tools/differences-index.py --check` (a stale index is only a warning there; regenerate it after merges).",
        "",
        "Entries under headings that describe no behaviour (method-parity member",
        "lists, stand-ins, work left to other layers, oracle notes) need no test",
        "and are listed as *not behaviour*. An entry that cannot run in CI says why.",
        "",
    ]
    need = [e for e in entries if e.needs_test]
    tested = [e for e in need if e.tests]
    out.append(
        f"{len(entries)} entries: {len(tested)} of {len(need)} behaviour entries have a test, "
        f"{sum(1 for e in entries if e.no_test is not None)} cannot be tested in CI, "
        f"{sum(1 for e in entries if NO_TEST_SECTIONS.search(e.section))} are not behaviour."
    )
    out.append("")
    crates = []
    for e in entries:
        if e.crate not in crates:
            crates.append(e.crate)
    for crate in crates:
        out += [f"## {crate}", "", "| Entry | Test |", "| --- | --- |"]
        for e in (x for x in entries if x.crate == crate):
            title = e.title.replace("|", "\\|")
            link = f"[{title}](../{e.file.relative_to(ROOT).as_posix()}#L{e.line})"
            if e.tests:
                cell = "<br>".join(f"[`{n}`](../{f}#L{l})" for f, l, n in e.tests)
            elif e.no_test is not None:
                cell = f"no test: {e.no_test}".replace("|", "\\|")
            elif NO_TEST_SECTIONS.search(e.section):
                cell = f"not behaviour ({e.section})"
            else:
                cell = "**missing**"
            out.append(f"| `{e.id}` {link} | {cell} |")
        out.append("")
    return "\n".join(out)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="exit 1 on gaps or a stale index")
    ap.add_argument("--assign", action="store_true", help="give entries without an id one")
    ap.add_argument("--gaps", action="store_true", help="print entries that still need a test")
    ap.add_argument("--allow-gaps", action="store_true", help="with --check, report entries with no test without failing")
    args = ap.parse_args()

    entries = read_entries()
    if args.assign:
        n = assign(entries)
        print(f"assigned {n} ids", file=sys.stderr)
        entries = read_entries()

    problems = []
    seen = {}
    for e in entries:
        rel = f"{e.file.relative_to(ROOT).as_posix()}:{e.line}"
        if not e.id:
            problems.append(f"{rel}: entry has no id (run with --assign)")
        elif e.id in seen:
            problems.append(f"{rel}: id {e.id} also used at {seen[e.id]}")
        else:
            seen[e.id] = rel
    problems += scan_tests(entries)
    for e in entries:
        if e.needs_test and not e.tests and not args.allow_gaps:
            problems.append(f"{e.file.relative_to(ROOT).as_posix()}:{e.line}: {e.id} has no test")

    text = write_index(entries) + "\n"
    if args.gaps:
        for e in entries:
            if e.needs_test and not e.tests:
                print(f"{e.id}\t{e.file.relative_to(ROOT).as_posix()}:{e.line}\t{e.title}")
        return 0
    if args.check:
        current = INDEX.read_text(encoding="utf-8") if INDEX.exists() else ""
        if current != text:
            # A warning only: every merge that moves an entry's line makes the
            # index stale, and parallel merges would keep main red for that.
            print("warning: docs/differences-index.md is stale: run python3 tools/differences-index.py", file=sys.stderr)
        for p in problems:
            print(p, file=sys.stderr)
        return 1 if problems else 0
    INDEX.write_text(text, encoding="utf-8")
    for p in problems:
        print(p, file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
