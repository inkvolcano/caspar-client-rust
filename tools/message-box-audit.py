#!/usr/bin/env python3
"""List every QMessageBox and QInputDialog of the C++ client and find its Rust counterpart.

    python3 tools/message-box-audit.py <casparcg-client checkout> > docs/parity/message-boxes.generated.md
    python3 tools/message-box-audit.py --check <casparcg-client checkout>

For each box in src/ (QMessageBox::question/information/warning/critical, a
`QMessageBox box(...)` set up by hand up to its exec(), and the QInputDialog
statics) the script reads the title, the icon, the buttons, the default and
escape buttons and the first literal of the text. It then looks for the title
as a string literal in the Rust sources (tests excluded) and reports the file,
and whether that file draws through the shared helper
(caspar_common::dialog / button_box, or caspar-panel-settings' modal::Prompt,
which is built on it). --check exits 1 when a box has no Rust counterpart or
its counterpart does not use the helper, unless it is listed in KNOWN below.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

# Boxes whose counterpart is reached another way, with the reason (title -> note).
KNOWN = {
    "CasparCG Client": "safe-start question: shown before any window exists, as a native "
    "message box (rfd) in caspar-ui/src/startup.rs; button order is the OS's own",
    "Could not open rundown": "caspar-ui host/rundown_file.rs warning_ui, title passed in from caspar-rundown-io",
    "Close Rundown": "caspar-panel-rundown unsaved.rs (UnsavedPrompt::spec)",
    "Quit Application": "caspar-panel-rundown unsaved.rs (UnsavedPrompt::spec)",
    "Recover Rundowns": "caspar-ui host/rundown_file.rs recovery_spec, title from caspar-rundown-io",
    "Not Stopped": "caspar-panel-status server_status.rs Warning (title from process rules)",
    "Not Started": "caspar-panel-status server_status.rs Warning (title from process rules)",
    "Disconnect?": "caspar-panel-status server_status.rs Dialog::Confirm",
    "title": "ServerStatusPanelWidget's confirm(title, text) for the server/scanner process actions: "
    "caspar-panel-status server_status.rs Dialog::Confirm",
    "Machines taking nothing": "text in caspar-push assignments.rs, drawn by main.rs on the helper",
    "Clear from the relay": "text in caspar-push window.rs, drawn by main.rs on the helper",
    "Bug Report": "caspar-updater ui.rs BugReportDialog (ButtonBox: Open Folder + Close, or OK)",
    "Auto-Loop Delay": "title in caspar-panel-rundown menus.rs, drawn by panel.rs on the helper",
    "Rundown Versions": "a window notice: caspar-ui app.rs window_prompts (modal::Prompt)",
    "Roll back and restart": "caspar-updater client_update.rs texts, ui.rs confirm() on the helper",
    "Install and restart": "caspar-updater client_update.rs texts, ui.rs confirm() on the helper",
    "Put back the previous build": "caspar-updater client_update.rs texts, ui.rs confirm() on the helper",
}

HELPER_MARKERS = ("caspar_common::dialog", "caspar_common::button_box", "modal::Prompt", "Prompt::", "MessageSpec")


def c_strings(expr):
    """The string literals in a C++ expression, adjacent ones joined."""
    out = []
    for m in re.finditer(r'"((?:[^"\\]|\\.)*)"', expr):
        out.append(m.group(1).encode().decode("unicode_escape", errors="replace"))
    return out


def split_args(text, start):
    """Arguments of the call whose '(' is at text[start]; returns (args, end)."""
    depth, i, args, cur, in_str = 0, start, [], [], False
    while i < len(text):
        c = text[i]
        if in_str:
            cur.append(c)
            if c == "\\":
                cur.append(text[i + 1])
                i += 1
            elif c == '"':
                in_str = False
        elif c == '"':
            in_str = True
            cur.append(c)
        elif c in "([{":
            depth += 1
            if depth > 1:
                cur.append(c)
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                args.append("".join(cur).strip())
                return args, i
            cur.append(c)
        elif c == "," and depth == 1:
            args.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
        i += 1
    return args, i


def buttons_of(expr):
    return [b for b in re.findall(r"QMessageBox::(\w+)", expr) if b not in ("StandardButton",)]


def scan_cpp(client):
    boxes = []
    for base, _, files in os.walk(os.path.join(client, "src")):
        for name in sorted(files):
            if not name.endswith(".cpp") or "/Tests" in base:
                continue
            path = os.path.join(base, name)
            rel = os.path.relpath(path, client)
            text = open(path, encoding="utf-8", errors="replace").read()
            for m in re.finditer(r"QMessageBox::(question|information|warning|critical)\s*\(", text):
                args, _ = split_args(text, m.end() - 1)
                line = text.count("\n", 0, m.start()) + 1
                kind = m.group(1)
                title = c_strings(args[1])[0] if len(args) > 1 and c_strings(args[1]) else args[1] if len(args) > 1 else ""
                body = " ".join(c_strings(args[2]))[:90] if len(args) > 2 else ""
                buttons = buttons_of(args[3]) if len(args) > 3 else (["Yes", "No"] if kind == "question" else ["Ok"])
                default = buttons_of(args[4])[0] if len(args) > 4 and buttons_of(args[4]) else ""
                boxes.append(dict(file=rel, line=line, kind=kind, title=title, text=body, buttons="|".join(buttons),
                                  default=default, escape="", extra=""))
            for m in re.finditer(r"QMessageBox (\w+)\s*(\([^;]*\))?;", text):
                var = m.group(1)
                line = text.count("\n", 0, m.start()) + 1
                end = text.find(var + ".exec()", m.end())
                if end < 0:
                    continue
                block = text[m.end():end]
                def setter(name):
                    s = re.search(re.escape(var) + r"\." + name + r"\s*\(", block)
                    if not s:
                        return None
                    a, _ = split_args(block, s.end() - 1)
                    return a[0] if a else ""
                title = setter("setWindowTitle")
                title = (c_strings(title) or [title or ""])[0]
                icon = setter("setIcon") or ""
                pix = setter("setIconPixmap") or ""
                kind = icon.replace("QMessageBox::", "").lower() or (
                    "warning (Attention.png)" if "Attention" in pix else "information (Information.png)" if "Information" in pix else "none")
                body = " ".join(c_strings(setter("setText") or ""))[:90]
                std = buttons_of(setter("setStandardButtons") or "")
                custom = [f"{c_strings(a)[0]}:{r}" for a, r in re.findall(re.escape(var) + r'\.addButton\(\s*("[^"]*")\s*,\s*QMessageBox::(\w+)Role', block)]
                std += buttons_of(" ".join(re.findall(re.escape(var) + r"\.addButton\((QMessageBox::\w+)\)", block)))
                default = setter("setDefaultButton") or ""
                escape = setter("setEscapeButton") or ""
                extra = []
                if "setInformativeText" in block:
                    extra.append("informative text")
                if "setDetailedText" in block:
                    extra.append("detailed text")
                if "NoFocus" in block:
                    extra.append("buttons Qt::NoFocus")
                if ".setText(" in block and re.search(r"button\(QMessageBox::\w+\)->setText", block):
                    extra.append("OK renamed")
                boxes.append(dict(file=rel, line=line, kind=kind, title=title, text=body,
                                  buttons="|".join(std + custom) or "(Ok added by Qt)",
                                  default=default.replace("QMessageBox::", ""), escape=escape.replace("QMessageBox::", ""),
                                  extra=", ".join(extra)))
            for m in re.finditer(r"QInputDialog::(get\w+)\s*\(", text):
                args, _ = split_args(text, m.end() - 1)
                line = text.count("\n", 0, m.start()) + 1
                title = (c_strings(args[1]) or [args[1]])[0] if len(args) > 1 else ""
                body = " ".join(c_strings(args[2]))[:90] if len(args) > 2 else ""
                boxes.append(dict(file=rel, line=line, kind="input " + m.group(1), title=title, text=body,
                                  buttons="Ok|Cancel", default="", escape="", extra="QInputDialog"))
    boxes.sort(key=lambda b: (b["file"], b["line"]))
    return boxes


def rust_sources():
    out = {}
    for base, dirs, files in os.walk(os.path.join(ROOT, "crates")):
        if "/tests" in base or "/target" in base or "/examples" in base or "/benches" in base:
            continue
        for name in files:
            if name.endswith(".rs"):
                path = os.path.join(base, name)
                text = open(path, encoding="utf-8").read()
                cut = text.find("#[cfg(test)]")
                out[os.path.relpath(path, ROOT)] = text if cut < 0 else text[:cut]
    return out


def find_rust(title, sources):
    lit = '"' + title.replace("\\", "\\\\").replace('"', '\\"') + '"'
    hits = [p for p, t in sources.items() if lit in t]
    return hits


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    check = "--check" in sys.argv
    if not args:
        print(__doc__)
        return 2
    boxes = scan_cpp(args[0])
    sources = rust_sources()
    problems = []
    print("| C++ | Kind | Title | Buttons | Default | Esc | Notes | Rust | Helper |")
    print("|---|---|---|---|---|---|---|---|---|")
    for b in boxes:
        hits = find_rust(b["title"], sources) if b["title"] else []
        helper = any(any(m in sources[h] for m in HELPER_MARKERS) for h in hits)
        rust = ", ".join(sorted(hits)) if hits else ""
        status = "yes" if helper else ""
        if b["title"] in KNOWN:
            status = status or "see note"
            rust = rust or KNOWN[b["title"]]
        elif not hits or not helper:
            problems.append(b)
            status = "**missing**" if not hits else "**no**"
        esc = b["escape"]
        print(f"| {b['file']}:{b['line']} | {b['kind']} | {b['title']} | {b['buttons']} | {b['default']} | {esc} | {b['extra']} | {rust} | {status} |")
    print()
    print(f"{len(boxes)} boxes, {len(problems)} without a counterpart on the shared helper.")
    if check and problems:
        for p in problems:
            print(f"  {p['file']}:{p['line']} {p['title']}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
