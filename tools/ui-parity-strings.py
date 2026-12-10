#!/usr/bin/env python3
"""Check that the visible texts of each ported .ui form appear in its Rust crate.

Usage: tools/ui-parity-strings.py /path/to/casparcg-client [docs/ui-layout/ui-layout.json]

For every form in FORMS below (the forms whose egui port has merged), collect
the texts a user sees or hovers: from the .ui file (text, title, window title,
tab and tool box labels, tooltips, status tips, placeholders, combo items,
tree column headers) and from string literals passed to setToolTip,
setPlaceholderText, setWindowTitle, addTab, insertTab and setText in the form's
own .cpp. Each one is looked up, as written and with Rust string escapes, in
the crate's src/. Prints a Markdown report of the texts not found.

A text that is not found is a lead, not a verdict: it can be a placeholder the
C++ overwrites at run time, a hidden column, or a text built from parts. The
report is reviewed by hand into docs/ui-layout/PARITY.md.
"""
import json
import os
import re
import sys

# form -> crate that ports it. Extend as panel crates merge.
FORMS = {
    "LibraryWidget": "caspar-panel-library",
    "DeviceFilterWidget": "caspar-panel-library",
    "PresetDialog": "caspar-panel-library",
    "RundownWidget": "caspar-panel-rundown",
    "RundownTreeWidget": "caspar-panel-rundown",
    "ServerStatusPanelWidget": "caspar-panel-status",
    "PerformancePanelWidget": "caspar-panel-status",
    "ActivityPanelWidget": "caspar-panel-status",
    "HttpResponsePanelWidget": "caspar-panel-status",
    "ClockWidget": "caspar-panel-status",
    "DurationWidget": "caspar-panel-status",
    "OscTimeWidget": "caspar-panel-status",
    "MainWindow": "caspar-ui",
}

UI_TEXT_KEYS = ["text", "title", "windowTitle", "toolTip", "statusTip", "placeholderText", "label"]
CALL_RE = re.compile(r"\b(setToolTip|setPlaceholderText|setWindowTitle|addTab|insertTab|setText|addAction|addMenu)\s*\(")
LIT_RE = re.compile(r'(?:QStringLiteral\(|tr\(|QString::fromUtf8\()?"((?:[^"\\]|\\.)*)"')


def walk(d):
    yield d
    for c in d.get("children", []):
        yield from walk(c)


def ui_texts(rec):
    out = []
    for w in walk(rec["root"]):
        for k in UI_TEXT_KEYS:
            v = w.get(k)
            if isinstance(v, str) and v.strip():
                out.append((f"{w.get('name')}.{k}", v))
        for k, v in w.get("attributes", {}).items():
            if isinstance(v, str) and v.strip():
                out.append((f"{w.get('name')}.{k}", v))
        for i, v in enumerate(w.get("items", []) or []):
            if v:
                out.append((f"{w.get('name')}.item[{i}]", v))
        for i, v in enumerate(w.get("columns", []) or []):
            if v:
                out.append((f"{w.get('name')}.column[{i}]", v))
    return out


def unescape_cpp(s):
    try:
        raw = bytes(s, "utf-8").decode("unicode_escape").encode("latin-1").decode("utf-8")
        return raw
    except Exception:
        return s


def code_texts(cpp_path):
    if not os.path.exists(cpp_path):
        return []
    src = open(cpp_path, encoding="utf-8", errors="replace").read()
    out = []
    for m in CALL_RE.finditer(src):
        # the argument list up to the matching close paren
        depth, i = 1, m.end()
        while i < len(src) and depth:
            c = src[i]
            if c == '"':
                i += 1
                while i < len(src) and src[i] != '"':
                    i += 2 if src[i] == "\\" else 1
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            i += 1
        args = src[m.end():i - 1]
        line = src.count("\n", 0, m.start()) + 1
        # adjacent literals concatenate; literals split by other code do not
        pieces = ["".join(LIT_RE.findall(run.group(0)))
                  for run in re.finditer(r'(?:"(?:[^"\\]|\\.)*"\s*)+', args)]
        for p in pieces:
            p = unescape_cpp(p)
            if len(p.strip()) >= 2 and re.search(r"[A-Za-z]", p) and not p.startswith(":/"):
                out.append((f"{os.path.basename(cpp_path)}:{line} {m.group(1)}", p))
    return out


def rust_corpus(crate):
    text = []
    for dp, _, fns in os.walk(os.path.join("crates", crate, "src")):
        for fn in fns:
            if fn.endswith(".rs"):
                text.append(open(os.path.join(dp, fn), encoding="utf-8").read())
    corpus = "\n".join(text)
    # undo Rust's line-continuation escapes so multi-line literals compare whole
    corpus = re.sub(r"\\\n\s*", "", corpus)
    return corpus


def found(text, corpus):
    variants = {text, text.replace("\n", "\\n"), text.replace('"', '\\"'),
                text.replace("\n", "\\n").replace('"', '\\"'), text.strip(), text.rstrip(":").strip()}
    if any(v and v in corpus for v in variants):
        return True
    # %1-style placeholders: compare the literal parts
    parts = [p for p in re.split(r"%\d", text) if len(p.strip()) >= 3]
    return bool(parts) and len(parts) < len(re.split(r"%\d", text)) + 1 and all(p in corpus for p in parts)


def main():
    src = sys.argv[1]
    js = sys.argv[2] if len(sys.argv) > 2 else "docs/ui-layout/ui-layout.json"
    recs = {r["form"]: r for r in json.load(open(js, encoding="utf-8"))}
    corpora = {}
    print("# Text parity leads\n")
    print("Generated by `tools/ui-parity-strings.py`. Texts from each ported form that do not")
    print("appear verbatim in its crate. Reviewed findings are in [PARITY.md](PARITY.md).\n")
    for form, crate in FORMS.items():
        rec = recs.get(form)
        if rec is None:
            continue
        corpus = corpora.setdefault(crate, rust_corpus(crate))
        cpp = os.path.join(src, os.path.splitext(rec["file"])[0] + ".cpp")
        texts = ui_texts(rec) + code_texts(cpp)
        seen, missing = set(), []
        for where, t in texts:
            if t in seen:
                continue
            seen.add(t)
            if not found(t, corpus):
                missing.append((where, t))
        print(f"## {form} -> {crate}\n")
        print(f"{len(seen)} texts, {len(missing)} not found.\n")
        for where, t in missing:
            shown = t.replace("\n", "\\n")
            if len(shown) > 120:
                shown = shown[:117] + "..."
            print(f"- `{where}`: {json.dumps(shown, ensure_ascii=False)}")
        print()


if __name__ == "__main__":
    main()
