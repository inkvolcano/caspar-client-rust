#!/usr/bin/env python3
"""Method-level parity audit for the shell, the remaining widgets and Push (work item 94).

What is still missing is written up by hand in docs/method-parity/shell-gaps.md.

    python3 tools/method-parity-shell.py <casparcg-client checkout> > docs/method-parity/shell.md

Scope: src/Widgets/*.h (the top-level widgets; Rundown, Inspector and Library are item 93's),
src/Widgets/Utils, src/Widgets/Action, src/Shell and src/Push. Every public method, slot, signal and
protected event handler a class or struct declares (constructors and destructors aside; private
helpers only for MainWindow) must either

  * have a Rust counterpart, found automatically as `fn <snake_case name>` in one of the crates
    that port the class (GROUPS below), or cited by its C++ name in one of them, or named by hand
    in docs/method-parity/shell.map, or
  * have a stated reason in that map, which points at the DIFFERENCES.md that explains it.

MainWindow is audited more closely: every menu action that setupMenu() adds, every QTimer it
starts and every event it handles is listed on its own, and each needs an entry in the map.

The map has one line per entry:

    Class::method = crates/<crate>/src/<file>.rs :: rust_name    (the counterpart; checked)
    Class::method ! reason                                       (no counterpart, and why)

A counterpart is checked: the file must exist and contain `rust_name` as a whole word. The
script exits 1 when a mapped file or name is missing, so a rename on the Rust side is caught.
"""

import os
import re
import sys
from collections import OrderedDict

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
MAP = os.path.join(REPO, "docs", "method-parity", "shell.map")

# Which crates port each class. The first crate is the owner; caspar-ui (the shell) and
# caspar-common (the rules headers) are always searched as well.
GROUPS = {
    "caspar-ui caspar-client": "MainWindow PanelHelper PanelResizeHandle WheelGuard",
    "caspar-client caspar-log caspar-ui": "Application Main",
    "caspar-panel-inspector": "InspectorUndo SimpleInspectorWidget",
    "caspar-panel-library": "PresetDialog",
    "caspar-panel-status caspar-updater": (
        "ServerStatusPanelWidget ActivityPanelWidget PerformancePanelWidget HttpResponsePanelWidget "
        "StatusBarWidget LogViewerDialog ClockWidget OscTimeWidget DurationWidget HoverNote"),
    "caspar-panel-settings caspar-settings": (
        "SettingsDialog AppearanceSettings DeviceDialog ImportDeviceDialog OscOutputDialog "
        "ServerConfigDialog ServerConfigFile LayoutEditorWidget LayoutPresetBar AboutDialog HelpDialog "
        "WhatsNewDialog SimpleIconDialog"),
    "caspar-preview caspar-panel-ndi caspar-ndi": (
        "LiveWidget LiveDialog PreviewWidget PreviewContentWidget PreviewAudioAnalyser AudioMeterWidget "
        "AudioLevelsWidget LoudnessMonitor LoudnessReadout NdiViewerWidget NdiPanelWidget NdiSourceQuery "
        "PresenterOutputDialog ReferenceCapture FrozenOutputs"),
    "caspar-sheets": (
        "SheetsPanelWidget SheetDataResolver SheetCacheServer SheetsActionsDialog SheetsProjectRegistry "
        "RelayClient RunSheet LiveRunSheet LiveRunSheetPage"),
    "caspar-ops": (
        "SimpleModeWidget ShotboxPanelWidget TriggerBanksPanelWidget TimeTriggers WatchFolders "
        "FindReplaceDialog ReadinessDialog RundownVersionsDialog SafeStart KeepAwake AsRunLogWriter "
        "MediaInfoClient TemplateInstaller"),
    "caspar-updater": (
        "UpdateDialog ServerDownloadDialog ServerReleaseWatcher ServerProcessControl ClientRestart "
        "RepoPublisher BugReport"),
    "caspar-rundown": "AutoLoopController ItemScheduler",
    "caspar-panel-action": "ActionWidget",
    "caspar-push": "PushWindow AssignmentsDialog PushTarget PushJob PushMain",
}
FILE_CRATES = {}
for crates, stems in GROUPS.items():
    for stem in stems.split():
        FILE_CRATES[stem] = crates.split()
# Qt event handlers have the same name in every widget, so a match by name says nothing: they always
# need a line in the map.
QT_HANDLERS = {"paintEvent", "showEvent", "hideEvent", "resizeEvent", "eventFilter", "closeEvent",
               "mousePressEvent", "mouseMoveEvent", "mouseReleaseEvent", "mouseDoubleClickEvent",
               "contextMenuEvent", "keyPressEvent", "enterEvent", "leaveEvent", "dragEnterEvent",
               "dragMoveEvent", "dropEvent", "wheelEvent", "changeEvent", "timerEvent", "main"}

SKIP_STATEMENT = re.compile(
    r"^(Q_OBJECT|Q_PROPERTY|Q_DISABLE_COPY|Q_ENUM|Q_DECLARE|friend|using|typedef|enum|static_assert|"
    r"struct|class|union|template\s*<)\b")

ACCESS = re.compile(r"^(public|protected|private)\s*(slots|Q_SLOTS)?\s*:|^(signals|Q_SIGNALS)\s*:")


def strip(text):
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
    text = re.sub(r"'(?:\\.|[^'\\])'", "''", text)
    return "\n".join("" if l.lstrip().startswith("#") else l for l in text.split("\n"))


def snake(name):
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", s)
    return s.lower()


def function_name(stmt):
    """The declared function's name, or None when the statement declares no function."""
    depth_angle = 0
    for i, ch in enumerate(stmt):
        if ch == "<":
            depth_angle += 1
        elif ch == ">":
            depth_angle = max(0, depth_angle - 1)
        elif ch == "=" and depth_angle == 0:
            return None  # a data member with an initialiser
        elif ch == "(" and depth_angle == 0:
            m = re.search(r"(~?[A-Za-z_]\w*|operator\s*\S+)\s*$", stmt[:i])
            if not m:
                return None
            name = m.group(1)
            if name in ("Q_SLOT", "Q_SIGNAL", "Q_INVOKABLE", "if", "for", "while", "decltype"):
                return None
            return name
    return None


def parse_classes(path):
    """Yield (class, access, name, line) for every function declared in a class or struct body."""
    raw = open(path, encoding="utf-8", errors="replace").read()
    text = strip(raw)
    out = []
    for m in re.finditer(r"\b(class|struct)\s+(?:\w+_EXPORT\s+)?(\w+)\s*(?:final\s*)?(:[^{;]*)?\{", text):
        kind, cls = m.group(1), m.group(2)
        start = m.end()
        # Find the matching close brace of this class body.
        depth, i = 1, start
        while i < len(text) and depth:
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
            i += 1
        body = text[start:i - 1]
        access = "public" if kind == "struct" else "private"
        stmt, depth, j = "", 0, 0
        stmt_line = None
        while j < len(body):
            ch = body[j]
            if depth == 0:
                if ch in ";{":
                    s = stmt.strip()
                    if ch == "{":
                        # Skip the inline body or nested type, remembering what came before it.
                        d, k = 1, j + 1
                        while k < len(body) and d:
                            d += {"{": 1, "}": -1}.get(body[k], 0)
                            k += 1
                        j = k
                    else:
                        j += 1
                    if s and not SKIP_STATEMENT.match(s):
                        s2 = re.sub(r"^(Q_SLOT|Q_SIGNAL|Q_INVOKABLE)\s+", "", s)
                        is_slot = s.startswith("Q_SLOT")
                        is_signal = s.startswith("Q_SIGNAL")
                        name = function_name(s2)
                        if name and not name.startswith("~") and name != cls and not name.startswith("operator"):
                            acc = "signal" if is_signal else ("slot" if is_slot else access)
                            line = raw[:m.start()].count("\n") + 1 + body[:j].count("\n") + 1
                            out.append((cls, acc, name, line))
                    stmt = ""
                    continue
                a = ACCESS.match(body[j:].lstrip(" \t"))
                if a and stmt.strip() == "":
                    access = "signal" if a.group(3) else (a.group(1) + (" slot" if a.group(2) else ""))
                    j = body.index(":", j) + 1
                    continue
            stmt += ch
            j += 1
    return out


def rust_index(crates):
    """name -> list of files that define `fn name` in the given crates."""
    idx = {}
    for crate in crates:
        root = os.path.join(REPO, "crates", crate)
        for dp, _, files in os.walk(root):
            if any(part in dp for part in ("/target", "/examples", "/tests", "/benches")):
                continue
            for f in files:
                if not f.endswith(".rs") or f == "build.rs":
                    continue
                p = os.path.join(dp, f)
                for fn in re.findall(r"\bfn\s+([a-z_][a-z0-9_]*)", open(p, encoding="utf-8").read()):
                    idx.setdefault(fn, []).append(os.path.relpath(p, REPO))
    return idx


def cite_index(crates):
    """camelCase word -> files of the given crates that mention it (in code or a doc comment)."""
    idx = {}
    for crate in crates:
        root = os.path.join(REPO, "crates", crate)
        for dp, _, files in os.walk(root):
            if any(part in dp for part in ("/target", "/examples", "/tests", "/benches")):
                continue
            for f in files:
                if f.endswith(".rs") and f != "build.rs":
                    p = os.path.join(dp, f)
                    for w in set(re.findall(r"\b[a-z][A-Za-z0-9]*[A-Z][A-Za-z0-9]*\b", open(p, encoding="utf-8").read())):
                        idx.setdefault(w, []).append(os.path.relpath(p, REPO))
    return idx


def read_map():
    entries, errors = OrderedDict(), []
    if not os.path.exists(MAP):
        return entries, errors
    for n, line in enumerate(open(MAP, encoding="utf-8"), 1):
        line = line.rstrip("\n")
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        m = re.match(r"^\s*([\w:]+(?:\[[^\]]*\])?)\s*([=!])\s*(.*)$", line)
        if not m:
            errors.append(f"shell.map:{n}: cannot read `{line}`")
            continue
        key, op, rest = m.groups()
        if op == "=":
            fm = re.match(r"^(\S+)\s*::\s*(.+?)\s*$", rest)
            if not fm:
                errors.append(f"shell.map:{n}: `= <file> :: <name>` expected")
                continue
            f, name = fm.groups()
            p = os.path.join(REPO, f)
            if not os.path.exists(p):
                errors.append(f"shell.map:{n}: {f} does not exist")
            elif not re.search((r"\b" if name[0].isalnum() or name[0] == "_" else "") + re.escape(name)
                               + (r"\b" if name[-1].isalnum() or name[-1] == "_" else ""),
                               open(p, encoding="utf-8").read()):
                errors.append(f"shell.map:{n}: `{name}` is not in {f}")
            entries[key] = ("port", f"`{f}` `{name}`")
        else:
            entries[key] = ("reason", rest.strip())
    return entries, errors


# What MainWindow.cpp does besides its declared methods. Menu entries are found by pattern; the
# timers, hidden actions and bus subscriptions are listed here by the code that makes them, and the
# script fails when one is no longer in MainWindow.cpp (the original changed: look again).
MAINWINDOW_TIMERS = {
    "constrainToScreen at start": r"singleShot\(0, this, \[this\]\(\) \{ constrainToScreen\(\); \}\);\s*\n\s*\n\s*// Recovery",
    "offerAutoSaveRecovery after 500 ms": r"singleShot\(500, this, \[this\]\(\) \{ offerAutoSaveRecovery\(\); \}\)",
    "WhatsNewDialog::showOnStartupIfEnabled after 10 s": r"singleShot\(10000, this, \[this\]\(\) \{ WhatsNewDialog::showOnStartupIfEnabled",
    "rundownItemSelected->updateReleaseHint": r"rundownItemSelected, this, \[this\]\(\) \{\s*if \(this->releaseArming.isArmed\(\)\)\s*QTimer::singleShot",
    "panic disarm": r"singleShot\(panicWindowMs\(\), this",
    "release hint after a key press while armed": r"while holding: the hint and the outlines follow it\.\s*if \(this->releaseArming\.isArmed\(\)\)\s*QTimer::singleShot",
    "release hint after a modifier release": r"isModifierKey\(key->key\(\)\)\)\s*QTimer::singleShot\(0, this, \[this\]\(\) \{ updateReleaseHint",
    "constrainToScreen after rebuildLayout": r"// Constrain after layout is rebuilt.\s*QTimer::singleShot\(0, this, \[this\]\(\) \{ constrainToScreen",
}
MAINWINDOW_ACTIONS = {
    "bank": r"QAction\* bankAction = new QAction\(this\)",
    "togglePreview": r"this->togglePreviewAction = new QAction\(this\)",
    "toggleAutostep": r"this->toggleAutostepAction = new QAction\(this\)",
    "panicShortcut": r"this->panicShortcut = new QShortcut\(Qt::Key_Escape, this\)",
}


def mainwindow_extras(src):
    """Menu entries, timers, hidden actions, handled events and bus subscriptions of MainWindow."""
    raw = open(os.path.join(src, "Widgets", "MainWindow.cpp"), encoding="utf-8", errors="replace").read()
    text = re.sub(r"/\*.*?\*/", "", raw, flags=re.S)
    line_of = lambda pos: text[:pos].count("\n") + 1
    extras, missing = [], []
    for m in re.finditer(r'(\w+)->addAction\(\s*"([^"]+)"', text):
        extras.append(("MainWindow", "menu", f"menu[{m.group(1)}:{m.group(2)}]", line_of(m.start())))
    for m in re.finditer(r'create(Undo|Redo)Action\(this, "([^"]+)"\)', text):
        extras.append(("MainWindow", "menu", f"menu[editMenu:{m.group(2)}]", line_of(m.start())))
    for m in re.finditer(r'(?:(\w+)->addMenu\(\s*"([^"]+)"|->setTitle\("([^"]+)"\))', text):
        title = m.group(2) or m.group(3)
        extras.append(("MainWindow", "menu", f"submenu[{title}]", line_of(m.start())))
    for name, pattern in MAINWINDOW_TIMERS.items():
        m = re.search(pattern, text)
        if m:
            extras.append(("MainWindow", "timer", f"timer[{name}]", line_of(m.start())))
        else:
            missing.append(f"timer[{name}]")
    for name, pattern in MAINWINDOW_ACTIONS.items():
        m = re.search(pattern, text)
        if m:
            extras.append(("MainWindow", "action", f"action[{name}]", line_of(m.start())))
        else:
            missing.append(f"action[{name}]")
    timers = len(re.findall(r"QTimer::singleShot\(", text)) + len(re.findall(r"new QTimer\(", text))
    if timers != len(MAINWINDOW_TIMERS):
        missing.append(f"MainWindow.cpp starts {timers} timers, MAINWINDOW_TIMERS lists {len(MAINWINDOW_TIMERS)}")
    for m in re.finditer(r"event->type\(\)\s*==\s*QEvent::(\w+)|case QEvent::(\w+)", text):
        extras.append(("MainWindow", "event", f"event[{m.group(1) or m.group(2)}]", line_of(m.start())))
    for m in re.finditer(r"&EventManager::getInstance\(\),\s*(?:SIGNAL\((\w+)\(|&EventManager::(\w+))", text):
        extras.append(("MainWindow", "bus", f"bus[{m.group(1) or m.group(2)}]", line_of(m.start())))
    for m in re.finditer(r"&DeviceManager::getInstance\(\),\s*SIGNAL\((\w+)\(", text):
        extras.append(("MainWindow", "bus", f"bus[{m.group(1)}]", line_of(m.start())))
    seen, out = set(), []
    for e in extras:
        if e[2] not in seen:
            seen.add(e[2])
            out.append(e)
    return out, missing


def free_functions(src, rel):
    """Free functions of the Main.cpp next to a header (Shell and Push have no Main.h)."""
    main = os.path.join(src, os.path.dirname(rel), "Main.cpp")
    out = []
    for n, line in enumerate(open(main, encoding="utf-8", errors="replace"), 1):
        m = re.match(r"^(?:static\s+)?[A-Za-z_][\w:<>]*\s+([a-zA-Z_]\w*)\(", line)
        if m:
            out.append(("Main" if rel.startswith("Shell/") else "PushMain", "free", m.group(1), n))
    return out


def headers(src):
    for d in ("Widgets", "Widgets/Utils", "Widgets/Action", "Shell", "Push"):
        full = os.path.join(src, d)
        for f in sorted(os.listdir(full)):
            if f.endswith(".h"):
                yield os.path.join(d, f)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    client = sys.argv[1]
    src = os.path.join(client, "src")
    entries, errors = read_map()
    used = set()
    rows = []  # (file, cls, acc, name, line, status, detail)
    for rel in headers(src):
        stem = os.path.splitext(os.path.basename(rel))[0]
        if stem == "Shared":
            continue
        crates = FILE_CRATES.get(stem)
        if crates is None and rel.startswith("Push/"):
            crates = FILE_CRATES["PushWindow"]
        if crates is None:
            errors.append(f"{rel}: no crate in GROUPS")
            crates = []
        idx = rust_index(crates)
        cites = cite_index(crates)
        decls = parse_classes(os.path.join(src, rel))
        if rel.startswith(("Shell/", "Push/")) and stem in ("Application", "PushWindow"):
            decls += free_functions(src, rel)
        if stem == "MainWindow":
            extra, missing = mainwindow_extras(src)
            decls += extra
            errors.extend(f"MainWindow.cpp: {m} not found (the original changed; look again)" for m in missing)
        seen = set()
        for cls, acc, name, line in decls:
            if acc == "private" and cls != "MainWindow":
                continue  # implementation detail; what it does is reached through a public method or slot
            if (cls, name) in seen:
                continue  # overloads are one entry
            seen.add((cls, name))
            key = f"{cls}::{name}"
            if key in entries:
                used.add(key)
                status, detail = entries[key]
            elif name.startswith(("menu[", "action[", "timer[", "event[", "bus[", "submenu[")) or name in QT_HANDLERS:
                status, detail = "gap", ""
            elif snake(name) in idx:
                own = sorted(set(idx[snake(name)]))
                status, detail = "auto", f"`{own[0]}` `{snake(name)}`" + (f" (+{len(own) - 1})" if len(own) > 1 else "")
            elif name in cites:
                files = sorted(set(cites[name]))
                status, detail = "cited", f"`{files[0]}` cites `{name}`" + (f" (+{len(files) - 1})" if len(files) > 1 else "")
            else:
                status, detail = "gap", ""
            where = rel
            if acc in ("menu", "timer", "event", "bus", "action"):
                where = "Widgets/MainWindow.cpp"
            elif acc == "free":
                where = os.path.join(os.path.dirname(rel), "Main.cpp")
            rows.append((where, cls, acc, name, line, status, detail))
    for key in entries:
        if key not in used:
            errors.append(f"shell.map: `{key}` matches no declaration (renamed upstream?)")

    gaps = [r for r in rows if r[5] == "gap"]
    total = len(rows)
    by = {s: sum(1 for r in rows if r[5] == s) for s in ("auto", "cited", "port", "reason", "gap")}
    print("# Method-level parity: shell, other widgets and Push\n")
    print("Generated by `python3 tools/method-parity-shell.py <casparcg-client>` (work item 94). Do not edit by hand;")
    print("edit `docs/method-parity/shell.map` and re-run. Scope: `src/Widgets/*.h` (not Rundown, Inspector or")
    print("Library, which are item 93's), `src/Widgets/Utils`, `src/Widgets/Action`, `src/Shell`, `src/Push`, plus every")
    print("menu action, timer, handled event and event-bus subscription of `MainWindow.cpp`.\n")
    print(f"{total} declarations: {by['auto']} found by name, {by['cited']} cited by name in the porting crate, {by['port']} mapped by hand, "
          f"{by['reason']} with a stated reason, **{by['gap']} without either**.\n")
    if errors:
        print("## Map errors\n")
        for e in errors:
            print(f"- {e}")
        print()
    if gaps:
        print("## Gaps\n")
        for rel, cls, acc, name, line, _, _ in gaps:
            print(f"- `src/{rel}:{line}` {cls}::{name} ({acc})")
        print()
    print("## Every declaration\n")
    cur = None
    for rel, cls, acc, name, line, status, detail in rows:
        if rel != cur:
            cur = rel
            print(f"\n### src/{rel}\n")
            print("| Declaration | Kind | Rust | |")
            print("|---|---|---|---|")
        mark = {"auto": "by name", "cited": "cited", "port": "mapped", "reason": "reason", "gap": "**gap**"}[status]
        print(f"| {cls}::{name} | {acc} | {detail} | {mark} |")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
