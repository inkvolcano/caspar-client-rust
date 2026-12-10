#!/usr/bin/env python3
"""From a change in the C++ client to the Rust files, oracles and golden files to look at.

    python3 tools/cpp-diff-to-rust.py <casparcg-client checkout> <range>
    python3 tools/cpp-diff-to-rust.py <casparcg-client checkout> 073ece65..main
    python3 tools/cpp-diff-to-rust.py <casparcg-client checkout> d7ff0134          # one commit
    python3 tools/cpp-diff-to-rust.py <casparcg-client checkout> --files src/Core/Commands/MovieCommand.h
    python3 tools/cpp-diff-to-rust.py <casparcg-client checkout> --since-pin       # pin..HEAD
    python3 tools/cpp-diff-to-rust.py ... --format json

--since-pin starts the range at the commit the golden files were last made from (the
ORIGINAL_COMMIT files under crates/; the oldest when they disagree) and ends it at the
range argument, or at the checkout's HEAD.

For every C++ file the range touches it prints:

* the work item and crate that own it, from the rules of tools/coverage-audit.py;
* the Rust crates, files and names the method-parity audits matched to its classes
  (docs/method-parity.md, docs/method-parity/widgets.md, docs/method-parity/shell.md);
* the oracles under oracle/ that compile or read it, how to rebuild each and the golden
  files each writes;
* the DIFFERENCES.md files that already say something about it.

A file no coverage rule claims is listed first, as "no rule": add one to coverage-audit.py
before porting it. docs/porting-changes.md is the playbook that uses this output.

The answer comes from the documents in this repository, so it is as current as the last
re-run of the audits. Needs only Python 3 and git. where_to_look() is the same report for
another script (the nightly golden-drift issue calls it).
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import subprocess
import sys
from dataclasses import asdict, dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
TEXT_EXT = (".sh", ".py", ".cpp", ".h", ".txt", ".md", ".pro", ".cmake", ".json", ".scenario")
CPP_EXT = (".h", ".cpp", ".mm", ".ui")
# A path or glob of the original, as oracles name it: Core/Commands/*.h, src/Shell/Main.cpp, AmcpDevice.h.
SOURCE_TOKEN = re.compile(r"[A-Za-z0-9_*][A-Za-z0-9_/*.-]*\.(?:h|cpp|mm|ui|py|php|sql|qrc)\b|[A-Za-z0-9_/]+/\*")
GOLDEN_TOKEN = re.compile(r"crates/[a-z0-9-]+/tests/[A-Za-z0-9_./-]*[A-Za-z0-9_/]")
CRATE_NAME = re.compile(r"\b(caspar-[a-z0-9]+(?:-[a-z0-9]+)*|qtcompat)\b")
RUST_FILE = re.compile(r"\b(?:crates/[a-z0-9-]+/(?:src|tests|examples)/)?[a-z0-9_/]+\.rs\b")
BACKTICK = re.compile(r"`([^`]+)`")
DEFINITION = re.compile(r"\b(?:fn|struct|enum|trait|type|const|static|mod)\s+([A-Za-z_][A-Za-z0-9_]*)"
                        r"|^\s*([A-Z][A-Za-z0-9_]*)\s*[({,]", re.M)


def load_coverage_audit():
    spec = importlib.util.spec_from_file_location("coverage_audit", REPO / "tools" / "coverage-audit.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# ------------------------------------------------------------------------------------------ git


def changed_files(client: Path, rev: str) -> list[tuple[str, str]]:
    """(status, path) for each file the range changes. A bare commit means that commit alone."""
    if ".." not in rev:
        rev = f"{rev}^!"
    out = subprocess.run(["git", "diff", "--name-status", "-M", rev, "--", "src", "tools"],
                         cwd=client, capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"git diff {rev} failed in {client}: {out.stderr.strip()}")
    files = []
    for line in out.stdout.splitlines():
        parts = line.split("\t")
        status = parts[0][0]
        if status == "R" and len(parts) == 3:
            files.append(("D", parts[1]))
            files.append(("A", parts[2]))
        elif len(parts) >= 2:
            files.append((status, parts[-1]))
    return files


# ------------------------------------------------------------------------------- method parity


@dataclass
class Parity:
    crates: set[str] = field(default_factory=set)
    files: set[str] = field(default_factory=set)        # crates/<crate>/src/x.rs
    names: dict[str, set[str]] = field(default_factory=dict)  # crate -> rust names
    open_rows: list[str] = field(default_factory=list)  # gap / host-to-call / elsewhere rows

    def name(self, crate: str, n: str) -> None:
        self.crates.add(crate)
        self.names.setdefault(crate, set()).add(n)


def _sections(text: str):
    """(heading, lines) for every ### section."""
    head, body = None, []
    for line in text.splitlines():
        if line.startswith("### "):
            if head:
                yield head, body
            head, body = line[4:].strip(), []
        elif line.startswith("## "):
            if head:
                yield head, body
            head, body = None, []
        elif head:
            body.append(line)
    if head:
        yield head, body


def _cells(line: str) -> list[str]:
    return [c.strip() for c in line.strip().strip("|").split("|")]


def read_parity(repo: Path) -> dict[str, Parity]:
    """Key: the C++ path relative to the client root without extension (src/Widgets/Rundown/Foo)."""
    found: dict[str, Parity] = {}

    def at(key: str) -> Parity:
        return found.setdefault(key, Parity())

    def rust_cell(p: Parity, cell: str, status: str, row: str) -> None:
        crates = CRATE_NAME.findall(cell)
        for f in RUST_FILE.findall(cell):
            if f.startswith("crates/"):
                p.files.add(f)
                p.crates.add(f.split("/")[1])
            elif crates:
                p.files.add(f"{crates[0]}::{f}")  # resolved later against the crate's sources
        names = [n.split("(")[0].strip() for n in BACKTICK.findall(cell)]
        for crate in crates[:1]:
            for n in names:
                if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_:]*", n):
                    p.name(crate, n.split("::")[-1])
            p.crates.add(crate)
        if re.search(r"gap|host to call|being ported elsewhere|not yet", status, re.I):
            p.open_rows.append(row)

    # docs/method-parity.md: "### Core/Commands/MovieCommand.h" (relative to src/).
    doc = repo / "docs" / "method-parity.md"
    if doc.exists():
        for head, body in _sections(doc.read_text(errors="replace")):
            if not head.endswith(".h"):
                continue
            p = at("src/" + head[:-2])
            for line in body:
                m = re.match(r"Same name in ([a-z0-9-]+): (.*)", line)
                if m:
                    p.crates.add(m.group(1))
                    for n in BACKTICK.findall(m.group(2)):
                        p.name(m.group(1), _snake(n.split("::")[-1]))
                elif line.startswith("| `"):
                    c = _cells(line)
                    if len(c) >= 4:
                        rust_cell(p, c[3], c[2], f"`{c[0].strip('`')}`: {c[2]}, {c[3]}")

    # widgets.md: "### Rundown/RundownTreeWidget" (relative to src/Widgets/).
    doc = repo / "docs" / "method-parity" / "widgets.md"
    if doc.exists():
        text = doc.read_text(errors="replace")
        text = text[text.find("## Everything, by class"):] if "## Everything, by class" in text else text
        for head, body in _sections(text):
            p = at("src/Widgets/" + head)
            cls = head.split("/")[-1]
            for line in body:
                if line.startswith("| `"):
                    c = _cells(line)
                    if len(c) >= 4:
                        rust_cell(p, c[3], c[2], f"`{cls}::{c[0].strip('`')}`: {c[2]}, {c[3]}")

    # shell.md: "### src/Widgets/MainWindow.h".
    doc = repo / "docs" / "method-parity" / "shell.md"
    if doc.exists():
        for head, body in _sections(doc.read_text(errors="replace")):
            p = at(os.path.splitext(head)[0])
            for line in body:
                if line.startswith("| ") and not line.startswith("| Declaration") and not line.startswith("|---"):
                    c = _cells(line)
                    if len(c) >= 3:
                        rust_cell(p, c[2], c[3] if len(c) > 3 else "", f"`{c[0]}`: {c[2]}")
                        if "Not yet" in c[2]:
                            p.open_rows.append(f"`{c[0]}`: {c[2]}")
    return found


def _own_names(stem: str) -> set[str]:
    """File stems a Rust port of this C++ class would likely use: RundownNdiInputWidget ->
    rundown_ndi_input_widget, ndi_input_widget, ndi_input."""
    base = _snake(stem)
    names = {base}
    for prefix in ("rundown_", "inspector_", "library_"):
        names |= {n.removeprefix(prefix) for n in names}
    for suffix in ("_widget", "_dialog", "_command", "_panel_widget", "_panel"):
        names |= {n.removesuffix(suffix) for n in names}
    return {n for n in names if n}


def _snake(name: str) -> str:
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name).lower()


class RustIndex:
    """Finds the file of a crate that defines a name."""

    def __init__(self, repo: Path):
        self.repo = repo
        self.cache: dict[str, list[tuple[str, str]]] = {}
        self.defs: dict[str, dict[str, set[str]]] = {}

    def sources(self, crate: str) -> list[tuple[str, str]]:
        if crate not in self.cache:
            root = self.repo / "crates" / crate / "src"
            files = []
            for dirpath, _, names in os.walk(root):
                for n in sorted(names):
                    if n.endswith(".rs"):
                        path = Path(dirpath) / n
                        files.append((str(path.relative_to(self.repo)), path.read_text(errors="replace")))
            self.cache[crate] = sorted(files)
        return self.cache[crate]

    def define(self, crate: str, name: str) -> list[str]:
        """Files of the crate that define name (fn, struct, enum variant, const, ...)."""
        if crate not in self.defs:
            defs: dict[str, set[str]] = {}
            for path, text in self.sources(crate):
                for m in DEFINITION.finditer(text):
                    defs.setdefault(m.group(1) or m.group(2), set()).add(path)
            self.defs[crate] = defs
        return sorted(self.defs[crate].get(name, ()))

    def by_tail(self, crate: str, tail: str) -> list[str]:
        return [p for p, _ in self.sources(crate) if p.endswith("/" + tail)]


# ------------------------------------------------------------------------------------- oracles


@dataclass
class Oracle:
    name: str
    rebuild: str
    patterns: list[str]
    golden: list[str]


def read_oracles(repo: Path) -> list[Oracle]:
    root = repo / "oracle"
    groups: dict[str, list[Path]] = {}
    for entry in sorted(root.iterdir()):
        if entry.is_dir():
            groups[entry.name] = [p for p in entry.rglob("*") if p.is_file() and p.suffix in TEXT_EXT
                                  and "build" not in p.relative_to(entry).parts[:-1]]
        elif entry.suffix in (".cpp", ".sh") and entry.name not in ("build.sh",):
            groups.setdefault(re.sub(r"(_oracle)?\.(cpp|sh)$", "", entry.name), []).append(entry)
    out = []
    for name, files in groups.items():
        text = "\n".join(f.read_text(errors="replace") for f in files)
        clean = re.sub(r"\$\{?[A-Z_]+\}?/(src/)?", " ", re.sub(r"[\"']", "", text))
        patterns = sorted({t.lstrip("/") for t in SOURCE_TOKEN.findall(clean)
                           if not t.startswith(("crates/", "oracle/", "tests/"))
                           and not t.endswith(("_oracle.cpp", "_oracle.h"))
                           and not t.lstrip("/").startswith("*")})
        golden = sorted({g.rstrip("/.") for g in GOLDEN_TOKEN.findall(text)})
        # Name the data, not the test that reads it, when the oracle names both.
        data = [g for g in golden if not g.endswith(".rs")]
        golden = data or golden
        sub = root / name
        if sub.is_dir():
            script = next((s for s in ("build.sh", "run.sh", f"{name}.sh") if (sub / s).exists()), None)
            rebuild = f"oracle/{name}/{script} <client>" if script else f"see oracle/{name}/"
        else:
            rebuild = "oracle/build.sh <client>"
        out.append(Oracle(name, rebuild, patterns, _collapse(golden)))
    return out


def _collapse(paths: list[str]) -> list[str]:
    """Drop entries that sit under another entry."""
    keep = []
    for p in sorted(paths, key=len):
        if not any(p.startswith(k + "/") or p == k for k in keep):
            keep.append(p)
    return sorted(keep)


def oracle_matches(oracle: Oracle, path: str, ambiguous: frozenset[str] = frozenset()) -> bool:
    """path: client-relative (src/Core/Commands/MovieCommand.cpp). Header and source count as one.
    A bare file name in an oracle (Main.cpp) only counts when it is not in ambiguous, the names
    more than one file of the client has."""
    rel = path[4:] if path.startswith("src/") else path
    stem, ext = os.path.splitext(rel)
    variants = {rel} | ({stem + e for e in CPP_EXT} if ext in CPP_EXT else set())
    for pat in oracle.patterns:
        if pat.startswith("src/"):
            pat = pat[4:]
        if "/" not in pat:
            if pat in ambiguous:
                continue
            if any(_glob(os.path.basename(v), pat) for v in variants):
                return True
        elif any(_glob(v, pat) or _glob(v, "*/" + pat) for v in variants):
            return True
    return False


def _glob(path: str, pattern: str) -> bool:
    """Shell glob where * stays inside one directory (fnmatch lets it cross /)."""
    rx = "".join("[^/]*" if c == "*" else "[^/]" if c == "?" else re.escape(c) for c in pattern)
    return re.fullmatch(rx, path) is not None


# ---------------------------------------------------------------------------------- the report


@dataclass
class Entry:
    path: str
    status: str
    item: str
    area: str
    item_status: str
    crates: list[str]
    rust_files: list[str]
    rust_names: dict[str, list[str]]
    oracles: list[dict]
    differences: list[str]
    open_parity: list[str]
    note: str = ""


def duplicate_names(client: Path) -> frozenset[str]:
    out = subprocess.run(["git", "ls-files", "src", "tools"], cwd=client, capture_output=True, text=True)
    seen: dict[str, int] = {}
    for f in out.stdout.splitlines():
        seen[os.path.basename(f)] = seen.get(os.path.basename(f), 0) + 1
    return frozenset(n for n, k in seen.items() if k > 1)


def differences_mentioning(repo: Path, stem: str) -> list[str]:
    hits = []
    pat = re.compile(r"\b" + re.escape(stem) + r"\b")
    for d in sorted((repo / "crates").glob("*/DIFFERENCES.md")):
        if pat.search(d.read_text(errors="replace")):
            hits.append(str(d.relative_to(repo)))
    return hits


def where_to_look(client: Path | None, rev: str | None = None, files: list[str] | None = None,
                  repo: Path = REPO) -> list[Entry]:
    audit = load_coverage_audit()
    parity = read_parity(repo)
    oracles = read_oracles(repo)
    index = RustIndex(repo)
    if files is not None:
        changes = [("M" if client is None or (client / f).exists() else "D", f) for f in files]
    else:
        changes = changed_files(client, rev)

    ambiguous = duplicate_names(client) if client else frozenset()
    entries = []
    for status, path in changes:
        root = str(client) if client else "/nonexistent"
        try:
            item = audit.classify(path, root)
        except OSError:
            item = None
        area, istatus = audit.ITEMS.get(item, ("", "")) if item is not None else ("", "")
        stem_path = os.path.splitext(path)[0]
        stem = os.path.basename(stem_path)
        crates = set(CRATE_NAME.findall(area))
        if item == "n/a":
            area = audit.NOT_PORTED.get(path, "not ported on purpose")

        rust_files: set[str] = set()
        names: dict[str, list[str]] = {}
        open_rows: list[str] = []
        p = parity.get(stem_path)
        if p:
            crates |= p.crates
            open_rows = p.open_rows
            for f in p.files:
                if "::" in f:
                    crate, tail = f.split("::", 1)
                    rust_files.update(index.by_tail(crate, tail))
                elif (repo / f).exists():
                    rust_files.add(f)
            for crate, ns in p.names.items():
                names[crate] = sorted(ns)
                if (repo / "crates" / crate).is_dir():
                    # Score each file by the members it defines; a name defined in many files
                    # (read_properties in every command) counts for little. lib.rs only re-exports.
                    hits: dict[str, float] = {}
                    for n in ns:
                        where = [f for f in index.define(crate, n) if not f.endswith("/lib.rs")]
                        for f in where:
                            hits[f] = hits.get(f, 0) + 1 / len(where)
                    own = _own_names(stem)
                    mine = [f for f in hits if os.path.basename(f)[:-3] in own]
                    ranked = sorted(hits.items(), key=lambda kv: (-kv[1], kv[0]))
                    if mine:
                        # The class has a file of its own here: that file, plus files that define
                        # names nothing else in the crate defines.
                        rust_files.update(mine)
                        rust_files.update(f for f, score in ranked[:4] if score >= 1)
                    else:
                        rust_files.update(f for f, _ in ranked[:4])

        matched = [o for o in oracles if oracle_matches(o, path, ambiguous)]
        for o in matched:
            for g in o.golden:
                crates.add(g.split("/")[1])

        note = ""
        if item is None:
            note = "no rule in tools/coverage-audit.py claims this file: add one (and an ITEMS entry if it is new work)"
            gap = audit.GAP_NOTES.get(stem_path)
            if gap:
                note += f". Known gap: {gap}"
        elif re.match(r"(src/Tests/|tools/test-)", path):
            note = "a test suite: docs/test-coverage.md (tools/test-port-audit.py) lists the Rust test of each check"
        elif not crates and item != "n/a":
            note = "the owning item names no crate; read docs/coverage.md for it"
        crates = {c for c in crates if (repo / "crates" / c).is_dir()}
        entries.append(Entry(
            path=path, status=status, item=str(item) if item is not None else "", area=area,
            item_status=istatus, crates=sorted(crates), rust_files=sorted(rust_files), rust_names=names,
            oracles=[{"name": o.name, "rebuild": o.rebuild, "golden": o.golden} for o in matched],
            differences=differences_mentioning(repo, stem) if stem else [],
            open_parity=open_rows[:8], note=note))
    entries.sort(key=lambda e: (e.item != "", e.path))
    return entries


STATUS = {"M": "changed", "A": "new", "D": "deleted", "R": "renamed", "C": "copied", "T": "type changed"}


def markdown(entries: list[Entry], heading: str = "##", limit: int | None = None) -> str:
    """The report as Markdown. limit caps the per-file details (summary tables stay whole)."""
    out = []
    w = out.append
    if not entries:
        return "No C++ file under src/ or tools/ changed.\n"
    unowned = [e for e in entries if not e.item]
    if unowned:
        w(f"{heading} No coverage rule ({len(unowned)})")
        w("")
        w("Add a rule to `tools/coverage-audit.py` (and an `ITEMS` entry for new work) before porting these.")
        w("")
        for e in unowned:
            w(f"- `{e.path}` ({STATUS.get(e.status, e.status)})")
        w("")

    crates: dict[str, list[str]] = {}
    oracles: dict[str, dict] = {}
    for e in entries:
        for c in e.crates:
            crates.setdefault(c, []).append(e.path)
        for o in e.oracles:
            oracles.setdefault(o["name"], {**o, "files": []})["files"].append(e.path)

    w(f"{heading} Crates to change")
    w("")
    if crates:
        w("| Crate | C++ files |")
        w("|---|---|")
        for c, fs in sorted(crates.items()):
            shown = ", ".join(f"`{os.path.basename(f)}`" for f in fs[:6]) + (f" and {len(fs) - 6} more" if len(fs) > 6 else "")
            w(f"| `{c}` | {shown} |")
    else:
        w("None found. Read docs/coverage.md for the files above.")
    w("")

    w(f"{heading} Oracles to rebuild")
    w("")
    if oracles:
        w("| Oracle | Rebuild | Golden files | Because of |")
        w("|---|---|---|---|")
        for name, o in sorted(oracles.items()):
            gold = "<br>".join(f"`{g}`" for g in o["golden"]) or "(see the oracle's README row)"
            because = ", ".join(f"`{os.path.basename(f)}`" for f in o["files"][:4]) + (" ..." if len(o["files"]) > 4 else "")
            w(f"| `{name}` | `{o['rebuild']}` | {gold} | {because} |")
    else:
        w("No oracle compiles or reads these files. If the change alters behaviour a Rust test should pin, "
          "add one (docs/porting-changes.md, step 2).")
    w("")

    w(f"{heading} File by file")
    w("")
    shown = entries if limit is None else entries[:limit]
    for e in shown:
        where = f"item {e.item}, {e.area}" if e.item else "no rule"
        w(f"<details><summary><code>{e.path}</code> ({STATUS.get(e.status, e.status)}): {_esc(where)}</summary>")
        w("")
        if e.note:
            w(f"- {e.note}")
        if e.crates:
            w("- Crates: " + ", ".join(f"`{c}`" for c in e.crates))
        if e.rust_files:
            w("- Rust files: " + ", ".join(f"`{f}`" for f in e.rust_files))
        for crate, ns in e.rust_names.items():
            more = f" and {len(ns) - 12} more" if len(ns) > 12 else ""
            w(f"- Names in `{crate}`: " + ", ".join(f"`{n}`" for n in ns[:12]) + more)
        for o in e.oracles:
            w(f"- Oracle `{o['name']}`: `{o['rebuild']}`")
        if e.differences:
            w("- Stated differences that name it: " + ", ".join(f"`{d}`" for d in e.differences))
        for row in e.open_parity:
            w(f"- Not finished in the port: {_esc(row)}")
        w("")
        w("</details>")
        w("")
    if limit is not None and len(entries) > limit:
        w(f"_{len(entries) - limit} more files: run `tools/cpp-diff-to-rust.py` locally for the rest._")
    return "\n".join(out).rstrip() + "\n"


def drift_section(client: Path, old: str, head: str, budget: int = 20_000) -> str:
    """The "Where to look" section of the nightly golden-drift issue: what the C++ commits
    between the golden files' pin (old) and the checked commit (head) touch, mapped to Rust.
    Kept under budget characters so the issue body stays under GitHub's limit."""
    try:
        entries = where_to_look(client, f"{old}..{head}")
    except SystemExit as e:  # the pin is not in a shallow checkout, say
        return f"### Where to look\n\n_Could not map the C++ changes: {e}_\n"
    intro = (f"### Where to look\n\nWhat `{old[:12]}..{head[:12]}` changes in the C++ client, mapped to the Rust "
             "crates, files and oracles by `tools/cpp-diff-to-rust.py`. The steps are in "
             "[docs/porting-changes.md](../blob/main/docs/porting-changes.md).\n\n")
    for limit in (None, 40, 20, 10, 0):
        text = intro + markdown(entries, heading="####", limit=limit)
        if len(text) <= budget:
            return text
    return intro + f"{len(entries)} files changed; run `tools/cpp-diff-to-rust.py <client> {old[:12]}..{head[:12]}`.\n"


def _esc(s: str) -> str:
    return s.replace("<", "&lt;").replace(">", "&gt;")


def golden_pins(repo: Path = REPO) -> dict[str, list[str]]:
    """commit -> ORIGINAL_COMMIT files that record it."""
    pins: dict[str, list[str]] = {}
    for f in sorted((repo / "crates").glob("*/tests/**/*ORIGINAL_COMMIT")):
        commit = f.read_text(errors="replace").strip().split()[0] if f.read_text().strip() else ""
        if re.fullmatch(r"[0-9a-f]{7,40}", commit):
            pins.setdefault(commit, []).append(str(f.relative_to(repo)))
    return pins


def oldest_pin(client: Path, pins: dict[str, list[str]]) -> str:
    """The pin every other pin descends from; with unrelated pins, the most used one."""
    known = [c for c in pins if subprocess.run(["git", "cat-file", "-e", c + "^{commit}"], cwd=client,
                                                capture_output=True).returncode == 0]
    if not known:
        raise SystemExit("none of the golden files' ORIGINAL_COMMIT commits is in the checkout; fetch its history")
    for c in known:
        if all(subprocess.run(["git", "merge-base", "--is-ancestor", c, o], cwd=client).returncode == 0
               for o in known):
            return c
    return max(known, key=lambda c: len(pins[c]))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("client", type=Path, help="casparcg-client checkout")
    ap.add_argument("range", nargs="?", help="commit range (a..b) or one commit")
    ap.add_argument("--files", nargs="+", help="client-relative paths instead of a range")
    ap.add_argument("--since-pin", action="store_true",
                    help="from the golden files' ORIGINAL_COMMIT to RANGE (a commit) or HEAD")
    ap.add_argument("--format", choices=("md", "json"), default="md")
    args = ap.parse_args()
    if not args.range and not args.files and not args.since_pin:
        ap.error("give a range, --since-pin or --files")
    client = args.client.resolve()
    if args.since_pin:
        pins = golden_pins()
        start = oldest_pin(client, pins)
        if len(pins) > 1:
            print(f"golden files are pinned to {len(pins)} commits; starting at {start[:12]}", file=sys.stderr)
        args.range = f"{start}..{args.range or 'HEAD'}"
    entries = where_to_look(client, args.range, args.files)
    if args.format == "json":
        json.dump([asdict(e) for e in entries], sys.stdout, indent=1)
        print()
    else:
        title = args.range or "the files given"
        sys.stdout.write(f"# Where to port {title}\n\n" + markdown(entries))
    return 0


if __name__ == "__main__":
    sys.exit(main())
