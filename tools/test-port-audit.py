#!/usr/bin/env python3
"""Test-port completeness audit (work item 91).

Lists every check in the original client's test suites and maps it to the
Rust test that ports it with the same wording.

    python3 tools/test-port-audit.py <casparcg-client checkout> > docs/test-coverage.md

Two kinds of suite are read:

* ``tools/test-*.cpp``: hand-rolled runners. A *check helper* is any function
  with parameters whose body bumps ``checks``/``failures`` or calls another
  helper (``expectTrue``, ``same``, ``near``, ``allowed`` ...). Every call to a
  helper outside a helper is one check, and so is every inline
  ``checks++ ... out << "  FAIL  ..."`` block. The wording is the string
  literals of the call's last argument (or of the FAIL line).
* ``src/Tests/*Test.cpp``: QtTest classes. Every private slot is a test
  function and every QCOMPARE / QVERIFY / QVERIFY2 in it is a check. A slot is
  ported when the workspace has ``fn <slot_in_snake_case>``; its checks are then
  compared by count against the assert macros in that Rust function, and
  QVERIFY2 messages are matched by wording. A Rust function with fewer assert
  macros than the slot has checks counts as missing until QT_REVIEWED says why.

Matching against the Rust side (string literals of the test code under ``crates/``:
files in a ``tests/`` folder or named ``tests.rs``, and everything after the
first ``#[cfg(test)]`` of any other file; whitespace collapsed):

* ``exact``     the whole message is a Rust string literal;
* ``contained`` it is part of a longer literal (the Rust test joined lines or
                added a suffix);
* ``fragments`` the message is built at run time (``QString("..%1").arg()``,
                ``"prefix: " + path``) and every literal piece of it is found;
* ``elsewhere`` found, but only outside the suite's owning crate (the crate
                most of its checks are found in); a hint that a short message
                matched an unrelated test, unless ELSEWHERE_OK says why;
* ``waived``    listed in WAIVED below, with the reason;
* ``MISSING``   none of the above.

The exit status is 1 when anything is MISSING, so CI can run it.
"""

import os
import re
import sys
from collections import defaultdict

# Checks that are deliberately not ported with the same wording, with why.
# Key: (suite file name, message as the report prints it).
WAIVED = {
    **{("test-push.cpp", m): "Qt scaffolding: the C++ test finds the PushWindow's widgets with findChildren "
       "before it can drive them. The Rust PushWindow's fields (source, packs, targets, results) are "
       "public, so there is nothing to look up; tests/push.rs drives them directly."
       for m in ("the templates folder field was found", "the pack list was found",
                 "the client table was found", "the file table was found")},
}

# Checks whose port legitimately lives outside the suite's owning crate: why.
ELSEWHERE_OK = {
}

# QtTest slots whose Rust function has fewer assert macros than the slot has
# checks, read by hand and found complete: why the count differs.
QT_REVIEWED = {
    ("DeviceManagerLockingTest.cpp", "channelLockChangedSignal"):
        "the three QCOMPAREs on the spy's arguments are one assert_eq! on the (server, channel, locked) tuple",
    ("EventManagerTest.cpp", "previewModeToggle"):
        "spy.count() and the argument are one assert_eq! on the drained event list",
    ("OscPacketGuardTest.cpp", "aSingleByteDoesNotEndTheControlListener"):
        "QVERIFY(true): reaching the end is the check, as in the Rust test",
    ("OscPacketGuardTest.cpp", "anEmptyDatagramDoesNotEndTheControlListener"):
        "QVERIFY(true): reaching the end is the check, as in the Rust test",
    ("OscPacketGuardTest.cpp", "junkOfALegalLengthDoesNotEndTheControlListener"):
        "QVERIFY(true): reaching the end is the check, as in the Rust test",
}

# Suites that are not test suites (no checks): what they are.
NOT_SUITES = {
    "test-mediaprobe.cpp": "a crash probe for Qt Multimedia's FFmpeg plugin (exit codes, no checks); "
    "the Rust preview decodes with its own FFmpeg bindings, so there is no plugin to probe",
    "test-paths-stubs.cpp": "link stubs for test-paths.cpp, no checks",
}

QT_CHECK_MACROS = ("QCOMPARE", "QVERIFY2", "QVERIFY", "QTRY_COMPARE", "QTRY_VERIFY")
QT_NON_TESTS = {"init", "cleanup", "initTestCase", "cleanupTestCase"}

# ----------------------------------------------------------------- C++ lexing


def strip_cpp_comments(src):
    """Blank out comments, keeping string literals and line numbers intact."""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif src.startswith("/*", i):
            j = src.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(re.sub(r"[^\n]", " ", src[i:j]))
            i = j
        elif c == "R" and src.startswith('R"', i) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            m = re.match(r'R"([^(\s]*)\(', src[i:])
            if not m:
                out.append(c)
                i += 1
                continue
            end = src.find(")" + m.group(1) + '"', i + m.end())
            end = n if end < 0 else end + len(m.group(1)) + 2
            out.append(src[i:end])
            i = end
        elif c == '"' or (c == "'" and not (i > 0 and src[i - 1].isalnum())):
            j = i + 1
            while j < n and src[j] != c:
                if src[j] == "\\":
                    j += 1
                if j < n and src[j] == "\n":
                    break
                j += 1
            out.append(src[i:j + 1])
            i = j + 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


CPP_ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", '"': '"', "'": "'", "0": "\0", "a": "\a"}


def cpp_unescape(body):
    out = []
    i = 0
    while i < len(body):
        c = body[i]
        if c == "\\" and i + 1 < len(body):
            e = body[i + 1]
            if e == "x":
                m = re.match(r"[0-9a-fA-F]+", body[i + 2:])
                out.append(chr(int(m.group(0), 16)) if m else "x")
                i += 2 + (len(m.group(0)) if m else 0)
                continue
            if e == "u":
                out.append(chr(int(body[i + 2:i + 6], 16)))
                i += 6
                continue
            out.append(CPP_ESCAPES.get(e, e))
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


STR_RE = re.compile(r'(?:u8|u|L)?R"([^(\s]*)\((.*?)\)\1"|(?:u8|u|L)?"((?:\\.|[^"\\\n])*)"', re.S)


def literal_runs(expr):
    """String literals in an expression; adjacent literals are joined."""
    runs = []
    last_end = None
    for m in STR_RE.finditer(expr):
        text = m.group(2) if m.group(2) is not None else cpp_unescape(m.group(3))
        if last_end is not None and expr[last_end:m.start()].strip() == "" and runs:
            runs[-1] += text
        else:
            runs.append(text)
        last_end = m.end()
    return runs


def matching_paren(src, open_idx):
    """Index of the ')' matching src[open_idx] == '(' (strings respected)."""
    depth = 0
    i = open_idx
    n = len(src)
    while i < n:
        c = src[i]
        if c == '"':
            m = STR_RE.match(src, i)
            if m:
                i = m.end()
                continue
        if c == "'":
            j = src.find("'", i + 1 + (1 if src[i + 1:i + 2] == "\\" else 0))
            i = j + 1 if j > 0 else i + 1
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n - 1


def split_args(argtext):
    args, depth, cur, i = [], 0, [], 0
    while i < len(argtext):
        c = argtext[i]
        if c == '"':
            m = STR_RE.match(argtext, i)
            if m:
                cur.append(m.group(0))
                i = m.end()
                continue
        if c in "([{<" and not (c == "<" and argtext[i:i + 2] == "<<"):
            depth += 1 if c != "<" else 0
        if c in ")]}":
            depth -= 1
        if c == "," and depth == 0:
            args.append("".join(cur))
            cur = []
        else:
            cur.append(c)
        i += 1
    if "".join(cur).strip():
        args.append("".join(cur))
    return args


FUNC_RE = re.compile(
    r"^(?:static\s+|inline\s+)*(?:[\w:<>,\s\*&]+?)\s+[\*&]?(\w+)\s*\(([^;{}]*)\)\s*(?:const\s*)?\{",
    re.M,
)


def functions(src):
    """(name, params, body_start, body_end) of top-level function definitions."""
    out = []
    for m in FUNC_RE.finditer(src):
        name = m.group(1)
        if name in ("if", "for", "while", "switch", "return", "catch"):
            continue
        brace = m.end() - 1
        end = matching_paren(src, brace)
        out.append((name, m.group(2).strip(), brace, end))
    # drop nested matches (lambdas etc. inside an earlier function)
    top = []
    for f in out:
        if top and f[2] < top[-1][3]:
            continue
        top.append(f)
    return top


def line_of(src, idx):
    return src.count("\n", 0, idx) + 1


def norm(s):
    return " ".join(s.split())


# ------------------------------------------------------------ tools/test-*.cpp


def tool_checks(path):
    raw = open(path, encoding="utf-8", errors="replace").read()
    src = strip_cpp_comments(raw)
    funcs = functions(src)
    helpers = set()
    changed = True
    while changed:
        changed = False
        for name, params, b, e in funcs:
            if name in helpers or not params or params == "void" or name == "main":
                continue
            body = src[b:e]
            if re.search(r"\b(checks|failures)\s*\+\+|\+\+\s*(checks|failures)\b", body) or any(
                re.search(r"\b%s\s*\(" % h, body) for h in helpers
            ):
                helpers.add(name)
                changed = True
    checks = []
    helper_spans = [(b, e) for name, _, b, e in funcs if name in helpers]

    def in_helper(i):
        return any(b <= i <= e for b, e in helper_spans)

    if helpers:
        call_re = re.compile(r"(?<![\w.:>])(%s)\s*\(" % "|".join(sorted(helpers, key=len, reverse=True)))
        for m in call_re.finditer(src):
            if in_helper(m.start()):
                continue
            # skip the definition itself
            before = src[max(0, m.start() - 40):m.start()]
            if re.search(r"\b(void|bool|int)\s+$", before):
                continue
            close = matching_paren(src, m.end() - 1)
            args = split_args(src[m.end():close])
            if not args:
                continue
            msg_runs = literal_runs(args[-1])
            if not msg_runs:
                # helper without a message argument: the literals of all args
                msg_runs = [r for a in args for r in literal_runs(a)]
            checks.append({
                "line": line_of(src, m.start()),
                "helper": m.group(1),
                "runs": msg_runs,
                "dynamic": bool(re.search(r"%\d", "".join(msg_runs))) or any(
                    re.search(r'"\s*\+|\+\s*"|\.arg\(', a) for a in args[-1:]
                ),
            })
    # inline checks: checks++ outside helpers followed by a FAIL line
    for m in re.finditer(r"\bchecks\s*\+\+|\+\+\s*checks\b", src):
        if in_helper(m.start()):
            continue
        f = src.find("FAIL", m.end())
        nxt = re.search(r"\bchecks\s*\+\+|\+\+\s*checks\b", src[m.end():])
        if f < 0 or (nxt and m.end() + nxt.start() < f):
            continue
        start = src.rfind('"', 0, f)
        semi = src.find(";", f)
        runs = literal_runs(src[start:semi])
        runs[0] = runs[0].replace("FAIL", "", 1)
        checks.append({
            "line": line_of(src, m.start()),
            "helper": "inline",
            "runs": runs,
            "dynamic": len(runs) > 1,
        })
    checks.sort(key=lambda c: c["line"])
    return checks


# ------------------------------------------------------------ src/Tests QtTest


def snake(name):
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", s)
    return s.lower()


def qt_checks(path):
    raw = open(path, encoding="utf-8", errors="replace").read()
    src = strip_cpp_comments(raw)
    slots = []
    for m in re.finditer(r"private\s+slots\s*:", src):
        # class body continues to the next access specifier or the class end
        nxt = re.search(r"\n\s*(public|protected|private)\s*(slots)?\s*:|\n\};", src[m.end():])
        end = m.end() + (nxt.start() if nxt else len(src))
        for f in re.finditer(r"\n\s*void\s+(\w+)\s*\(\s*\)\s*\{", src[m.end():end]):
            name = f.group(1)
            brace = m.end() + f.end() - 1
            close = matching_paren(src, brace)
            if name in QT_NON_TESTS or name.endswith("_data"):
                continue
            body = src[brace:close]
            checks = []
            for c in re.finditer(r"\b(%s)\s*\(" % "|".join(QT_CHECK_MACROS), body):
                cl = matching_paren(body, c.end() - 1)
                text = norm(body[c.end():cl])
                args = split_args(body[c.end():cl])
                runs = literal_runs(args[-1]) if c.group(1) == "QVERIFY2" and len(args) > 1 else []
                checks.append({
                    "line": line_of(src, brace + c.start()),
                    "macro": c.group(1),
                    "text": text,
                    "runs": runs,
                })
            slots.append({"name": name, "line": line_of(src, brace), "checks": checks})
    return slots


# ------------------------------------------------------------------ Rust side

RUST_STR_RE = re.compile(r'b?r(#*)"(.*?)"\1|b?"((?:\\.|[^"\\])*)"', re.S)


def rust_unescape(body):
    body = re.sub(r"\\\n\s*", "", body)
    out, i = [], 0
    while i < len(body):
        c = body[i]
        if c == "\\" and i + 1 < len(body):
            e = body[i + 1]
            if e == "u":
                m = re.match(r"\{([0-9a-fA-F_]+)\}", body[i + 2:])
                if m:
                    out.append(chr(int(m.group(1).replace("_", ""), 16)))
                    i += 2 + m.end()
                    continue
            if e == "x":
                out.append(chr(int(body[i + 2:i + 4], 16)))
                i += 4
                continue
            out.append(CPP_ESCAPES.get(e, e))
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def strip_rust_comments(src, literals=None):
    out, i, n = [], 0, len(src)
    while i < n:
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif src.startswith("/*", i):
            j = src.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(re.sub(r"[^\n]", " ", src[i:j]))
            i = j
        elif src[i] == '"' or (src[i] == "r" and re.match(r'r#*"', src[i:]) and not (i and (src[i - 1].isalnum() or src[i - 1] == "_") and not (src[i - 1] == "b" and not (i > 1 and (src[i - 2].isalnum() or src[i - 2] == "_"))))):
            m = RUST_STR_RE.match(src, i)
            if not m:
                out.append(src[i])
                i += 1
                continue
            if literals is not None:
                literals.append((i, m.group(2) if m.group(2) is not None else rust_unescape(m.group(3))))
            out.append(m.group(0))
            i = m.end()
        elif src[i] == "'" and re.match(r"'(\\.|[^\\'])'", src[i:]):
            m = re.match(r"'(\\[^']*|[^\\'])'", src[i:])
            out.append(m.group(0))
            i += m.end()
        else:
            out.append(src[i])
            i += 1
    return "".join(out)


class RustIndex:
    def __init__(self, root):
        self.literals = []          # (normalised text, file, line)
        self.exact = {}
        self.by_crate = defaultdict(list)
        self.fns = defaultdict(list)  # name -> [(file, line, assert count)]
        self.root = root
        for dirpath, dirs, files in os.walk(os.path.join(root, "crates")):
            dirs[:] = [d for d in dirs if d not in ("target", "golden")]
            for f in files:
                if not f.endswith(".rs"):
                    continue
                p = os.path.join(dirpath, f)
                rel = os.path.relpath(p, root)
                lits = []
                src = strip_rust_comments(open(p, encoding="utf-8", errors="replace").read(), lits)
                parts = rel.split(os.sep)
                whole_file_is_test = "tests" in parts or f == "tests.rs" or "tests" in f
                cfg_test = src.find("#[cfg(test)]")
                for start, text in lits:
                    t = norm(text)
                    if not t:
                        continue
                    if not (whole_file_is_test or (cfg_test >= 0 and start > cfg_test)):
                        continue  # only test code ports a check
                    ln = line_of(src, start)
                    self.literals.append((t, rel, ln))
                    self.exact.setdefault(t, (rel, ln))
                    self.by_crate[parts[1]].append((t, rel, ln))
                for m in re.finditer(r"\bfn\s+(\w+)\s*(?:<[^>]*>)?\s*\([^)]*\)[^{;]*\{", src):
                    close = matching_paren(src, m.end() - 1)
                    body = src[m.end():close]
                    asserts = len(re.findall(r"\b(assert\w*|expect\w*|check\w*|same\w*|near)!?\s*\(", body))
                    self.fns[m.group(1)].append((rel, line_of(src, m.start()), asserts))
        self.literals.sort(key=lambda x: -len(x[0]))
        self.all_literals = self.literals
        self.all_exact = self.exact
        for lits in self.by_crate.values():
            lits.sort(key=lambda x: -len(x[0]))

    def find_in(self, crate, runs, dynamic):
        """find(), but only in one crate's test code (None: everywhere)."""
        if crate is None:
            self.literals, self.exact = self.all_literals, self.all_exact
        else:
            self.literals = self.by_crate.get(crate, [])
            self.exact = {}
            for t, rel, ln in reversed(self.literals):
                self.exact[t] = (rel, ln)
        try:
            return self.find(runs, dynamic)
        finally:
            self.literals, self.exact = self.all_literals, self.all_exact

    def find(self, runs, dynamic):
        msg = norm("".join(runs))
        if not msg:
            return ("MISSING", None)
        if not dynamic and msg in self.exact:
            return ("exact", self.exact[msg])
        if not dynamic:
            for t, rel, ln in self.literals:
                if msg in t:
                    return ("contained", (rel, ln))
        pieces = [norm(p) for r in runs for p in re.split(r"%\d+", r)]
        pieces = [re.sub(r"(\s*\(got)?[\s:;,(]*$", "", p) for p in pieces]
        pieces = [p for p in pieces if len(p) >= 3]
        if not pieces:
            return ("MISSING", None)
        if len(pieces) == 1 and pieces[0] in self.exact:
            return ("exact", self.exact[pieces[0]])
        where = None
        for p in pieces:
            hit = self.exact.get(p)
            if not hit:
                for t, rel, ln in self.literals:
                    if p in t:
                        hit = (rel, ln)
                        break
            if not hit:
                # a Rust format string may split the piece at its own {}
                sub = [s for s in re.split(r"\{[^}]*\}", p) if len(s.strip()) >= 3]
                if not sub:
                    return ("MISSING", None)
                for s in sub:
                    s = norm(s)
                    if not any(s in t for t, _, _ in self.literals):
                        return ("MISSING", None)
                hit = where or ("?", 0)
            where = where or hit
        return ("fragments", where)


# --------------------------------------------------------------------- report


def md_escape(s):
    s = s.replace("\n", "\\n").replace("|", "\\|")
    return s if len(s) <= 160 else s[:157] + "..."


def loc(hit):
    return "`%s:%d`" % hit if hit and hit[0] != "?" else ""


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    client = sys.argv[1]
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    rust = RustIndex(root)

    tool_files = sorted(f for f in os.listdir(os.path.join(client, "tools")) if re.match(r"test-.*\.cpp$", f))
    qt_files = sorted(f for f in os.listdir(os.path.join(client, "src", "Tests")) if f.endswith("Test.cpp"))

    summary = []
    sections = []
    missing_total = 0
    total = 0

    for f in tool_files:
        if f in NOT_SUITES:
            summary.append((f, 0, 0, 0, "not a suite: " + NOT_SUITES[f]))
            continue
        checks = tool_checks(os.path.join(client, "tools", f))
        # The suite's owning crate is the one most of its checks are found in.
        # A check is looked for there first, and found only in another crate it
        # is marked "elsewhere" so a short message ("stop", "newest first") that
        # happens to appear in an unrelated test is not taken as its port.
        owners = defaultdict(int)
        for c in checks:
            st, hit = rust.find(c["runs"], c["dynamic"])
            if hit and hit[0] != "?":
                owners[hit[0].split(os.sep)[1]] += 1
        owner = max(owners, key=owners.get) if owners else None
        rows = []
        miss = 0
        for c in checks:
            shown = "".join(c["runs"])
            key = (f, md_escape(shown))
            if key in WAIVED:
                status, hit = "waived", None
            else:
                status, hit = rust.find_in(owner, c["runs"], c["dynamic"])
                if status == "MISSING" and owner is not None:
                    status, hit = rust.find_in(None, c["runs"], c["dynamic"])
                    if status != "MISSING":
                        status = "elsewhere"
                    if key in ELSEWHERE_OK:
                        status = "%s (%s)" % (status, ELSEWHERE_OK[key])
            if status == "MISSING":
                miss += 1
            rows.append("| %d | %s | %s | %s |" % (c["line"], md_escape(shown) or "*(no text)*",
                                                  "**MISSING**" if status == "MISSING" else status,
                                                  WAIVED.get(key, loc(hit))))
        total += len(checks)
        missing_total += miss
        summary.append((f, len(checks), len(checks) - miss, miss, "owner: %s" % owner if owner else ""))
        sections.append("### tools/%s\n\n| Line | Check | Status | Rust |\n|---:|---|---|---|\n%s\n"
                        % (f, "\n".join(rows)))

    for f in qt_files:
        slots = qt_checks(os.path.join(client, "src", "Tests", f))
        rows = []
        n_checks = sum(len(s["checks"]) for s in slots)
        miss = 0
        for s in slots:
            fn = snake(s["name"])
            hits = rust.fns.get(fn, [])
            key = (f, s["name"])
            if key in WAIVED:
                status, where = "waived", WAIVED[key]
                ported = True
            elif hits:
                rel, ln, asserts = max(hits, key=lambda h: h[2])
                status = "ported"
                where = "`%s:%d` `%s` (%d asserts)" % (rel, ln, fn, asserts)
                ported = True
                if asserts < len(s["checks"]):
                    if key in QT_REVIEWED:
                        where += ": " + QT_REVIEWED[key]
                    else:
                        # fewer asserts than checks and nobody has said why
                        status, ported = "**MISSING** (fewer asserts)", True
            else:
                status, where, ported = "**MISSING**", "`%s`" % fn, False
            for c in s["checks"]:
                st = status
                if ported and c["runs"] and key not in WAIVED:
                    ms, hit = rust.find(c["runs"], True)
                    if ms == "MISSING":
                        st = "**MISSING** (message)"
                if st.startswith("**MISSING"):
                    miss += 1
                rows.append("| %d | %s | `%s(%s)` | %s | %s |" % (
                    c["line"], s["name"], c["macro"], md_escape(c["text"]), st, where))
            if not s["checks"]:
                rows.append("| %d | %s | *(no checks: passes when it does not crash)* | %s | %s |"
                            % (s["line"], s["name"], status, where))
        total += n_checks
        missing_total += miss
        summary.append(("src/Tests/" + f, n_checks, n_checks - miss, miss, "%d test functions" % len(slots)))
        sections.append("### src/Tests/%s\n\n| Line | Test function | Check | Status | Rust |\n|---:|---|---|---|---|\n%s\n"
                        % (f, "\n".join(rows)))

    out = []
    out.append("# Test-port coverage\n")
    out.append("Every check in the original client's test suites, and the Rust test that ports it. "
               "Generated by `python3 tools/test-port-audit.py <casparcg-client>`; do not edit by hand. "
               "How checks are found and matched is in the script's docstring. QtTest slots are matched "
               "by name (`fn` in snake case); their QCOMPARE/QVERIFY lines are listed with the Rust function "
               "and its assert count so a reviewer can compare them.\n")
    out.append("**%d checks, %d ported, %d missing.**\n" % (total, total - missing_total, missing_total))
    out.append("| Suite | Checks | Ported | Missing | Note |\n|---|---:|---:|---:|---|")
    for f, n, p, m, note in summary:
        out.append("| %s | %d | %d | %s | %s |" % (f, n, p, "**%d**" % m if m else "0", note))
    out.append("\n## Checks\n")
    out.extend(sections)
    print("\n".join(out))
    return 1 if missing_total else 0


if __name__ == "__main__":
    sys.exit(main())
