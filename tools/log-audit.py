#!/usr/bin/env python3
"""Every line the original client writes to its log, and whether the port
writes it too, at the same level.

    python3 tools/log-audit.py <casparcg-client checkout> > docs/log-messages.md

Finds each qDebug/qInfo/qWarning/qCritical/qFatal call in src/ (not src/Tests,
not lib/), takes the longest fixed piece of its text (between the printf
placeholders), and looks for that piece in crates/*/src. A hit counts as the
same level when a log macro of that level (log:: or tracing::, or
caspar_log::fatal / panic! for qFatal) is within the five lines before it.
"""
import os
import re
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LEVELS = {"qDebug": "debug", "qInfo": "info", "qWarning": "warn", "qCritical": "error", "qFatal": "fatal"}
CALL = re.compile(r"\b(qDebug|qInfo|qWarning|qCritical|qFatal)\s*\(")
STREAM = re.compile(r"\b(qDebug|qInfo|qWarning|qCritical)\s*\(\s*\)\s*(?:\.\s*noquote\s*\(\s*\)\s*)?<<")
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
PLACEHOLDER = re.compile(r"%(?:[-+ #0]*\d*(?:\.\d+)?(?:ll|l|h|z)?[sdiuxXfgcp]|\d{1,2})")
DIFFERENCE = re.compile(r"//\s*difference:\s*([a-z0-9-]+/[a-z0-9-]+)")
RUST_LEVEL = re.compile(r"\b(?:log|tracing)::(error|warn|info|debug|trace)!|\b(error|warn|info|debug|trace)!\s*\(|caspar_log::(fatal)|\b(panic)!")


def unescape(s):
    return s.replace('\\"', '"').replace("\\\\", "\\").replace("\\n", "\n").replace("\\t", "\t")


def call_text(src, start):
    """The source of a call from its opening parenthesis to the matching one."""
    depth = 0
    i = start
    in_str = False
    while i < len(src):
        c = src[i]
        if in_str:
            if c == "\\":
                i += 1
            elif c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return src[start:i + 1]
        elif c == ";" and depth <= 1:
            return src[start:i]
        i += 1
    return src[start:]


def format_of(args):
    """The format string: the first run of adjacent literals."""
    m = re.match(r'\s*\(\s*((?:"(?:[^"\\]|\\.)*"\s*)+)', args)
    if not m:
        return None
    return "".join(unescape(x) for x in LITERAL.findall(m.group(1)))


def original_calls(client):
    calls = []
    src_root = os.path.join(client, "src")
    for dirpath, _, files in os.walk(src_root):
        rel_dir = os.path.relpath(dirpath, client)
        if rel_dir.startswith(("src/Tests", "src/lib")):
            continue
        for name in sorted(files):
            if not name.endswith((".cpp", ".h")):
                continue
            path = os.path.join(dirpath, name)
            src = open(path, encoding="utf-8", errors="replace").read()
            for m in CALL.finditer(src):
                line = src.count("\n", 0, m.start()) + 1
                prefix = src[src.rfind("\n", 0, m.start()) + 1:m.start()]
                if prefix.lstrip().startswith(("//", "*", "#")):
                    continue
                args = call_text(src, m.end() - 1)
                text = format_of(args)
                pieces = None
                if text is None:
                    sm = STREAM.match(src, m.start())
                    if not sm:
                        continue
                    stmt = src[sm.end():src.find(";", sm.end())]
                    # `qDebug() << "a" << x << "b"`: each literal is a fixed
                    # piece; QDebug's spacing between them is the port's to copy.
                    pieces = [unescape(x) for x in LITERAL.findall(stmt)]
                    text = " ".join(pieces) or None
                    if text is None:
                        continue
                calls.append((os.path.relpath(path, client), line, m.group(1), text, pieces))
    return calls


def anchor(text, pieces=None):
    pieces = [p.strip() for p in (pieces if pieces is not None else PLACEHOLDER.split(text))]
    pieces = [p for p in pieces if len(p) >= 6]
    return max(pieces, key=len) if pieces else None


def rust_sources():
    out = []
    crates = os.path.join(ROOT, "crates")
    for dirpath, _, files in os.walk(crates):
        if "/target" in dirpath or "/tests" in dirpath:
            continue
        for name in files:
            if name.endswith(".rs"):
                path = os.path.join(dirpath, name)
                out.append((os.path.relpath(path, ROOT), open(path, encoding="utf-8").read().split("\n")))
    return out


def find(rust, piece):
    """[(file, line, level or None, difference id or None)] where `piece`
    appears in Rust source. A `// difference: crate/slug` comment on the line
    or in the five before marks a deliberate difference (DIFFERENCES.md)."""
    hits = []
    # Rust source escapes quotes and backslashes in string literals too.
    needles = {piece, piece.replace("\\", "\\\\").replace('"', '\\"'), piece.replace("\n", "\\n")}
    for path, lines in rust:
        for i, line in enumerate(lines):
            if any(n in line for n in needles):
                level = None
                # A comment that quotes the line writes nothing.
                in_comment = line.lstrip().startswith("//")
                for back in range(i, max(-1, i - 6), -1):
                    if in_comment:
                        break
                    m = RUST_LEVEL.search(lines[back])
                    if m:
                        level = next(g for g in m.groups() if g)
                        level = "fatal" if level == "panic" else level
                        break
                tag = None
                for back in range(i, max(-1, i - 6), -1):
                    t = DIFFERENCE.search(lines[back])
                    if t:
                        tag = t.group(1)
                        break
                hits.append((path, i + 1, level, tag))
    return hits


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    client = sys.argv[1]
    calls = original_calls(client)
    rust = rust_sources()
    rows = []
    counts = defaultdict(int)
    for path, line, macro, text, pieces in calls:
        piece = anchor(text, pieces)
        want = LEVELS[macro]
        if piece is None:
            status, where = "too short to find", ""
        else:
            hits = find(rust, piece)
            same = [h for h in hits if h[2] == want]
            tagged = [h for h in hits if h[3]]
            other = [h for h in hits if h[2] and h[2] != want]
            if same:
                status, where = "ported", f"{same[0][0]}:{same[0][1]}"
            elif tagged:
                status = "differs on purpose"
                where = f"{tagged[0][0]}:{tagged[0][1]} (`{tagged[0][3]}`)"
            elif other:
                status, where = f"level {other[0][2]}", f"{other[0][0]}:{other[0][1]}"
            elif hits:
                status, where = "text only", f"{hits[0][0]}:{hits[0][1]}"
            else:
                status, where = "missing", ""
        counts[status] += 1
        shown = text.replace("|", "\\|").replace("\n", "\\n")
        if len(shown) > 110:
            shown = shown[:107] + "..."
        rows.append((path, line, macro, shown, status, where))

    print("# Log messages: original vs port")
    print()
    print("Generated by `python3 tools/log-audit.py <casparcg-client checkout>`; do not edit by hand.")
    print()
    print("Every `qDebug`/`qInfo`/`qWarning`/`qCritical`/`qFatal` in the original's `src/` (not")
    print("`src/Tests`, not `lib/`) and where the port writes the same text. *ported*: same text, a")
    print("log macro of the same level just above it (`qCritical` = `log::error!`, `qWarning` =")
    print("`warn!`, `qInfo` = `info!`, `qDebug` = `debug!`, `qFatal` = `caspar_log::fatal`/`panic!`).")
    print("*level X*: found, at another level. *text only*: the text is in the port but not in a log")
    print("call nearby (a status bar text, an error value, a log call further away). *differs on")
    print("purpose*: a `// difference:` comment at the port's line names the DIFFERENCES.md entry")
    print("that says why the line is not written, or not at the original's level. *missing*: not")
    print("found; the crate that owns that file has not written it, or worded it differently.")
    print()
    print("| Status | Calls |")
    print("|---|---:|")
    for status in sorted(counts):
        print(f"| {status} | {counts[status]} |")
    print(f"| **total** | **{len(rows)}** |")
    print()
    current = None
    for path, line, macro, shown, status, where in rows:
        top = os.path.dirname(path)
        if top != current:
            current = top
            print(f"\n## {top}\n")
            print("| Where | Level | Text | Status | Port |")
            print("|---|---|---|---|---|")
        print(f"| {os.path.basename(path)}:{line} | {macro} | `{shown}` | {status} | {where} |")


if __name__ == "__main__":
    main()
