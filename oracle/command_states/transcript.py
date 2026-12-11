"""Turns what the harness saw in one cell into the transcript block.

crates/caspar-client/tests/e2e/command_states.rs builds the same block from
the Rust window, line for line; keep the two in step.

    == STATE | COMMAND
    enabled: no                    menu entry greyed out (menu commands only)
    checked: no -> yes             a ticked entry's tick, when it has one
    modal: TITLE | TEXT            a modal window opened (closed again with Esc)
    window: TITLE                  a window that is open after and was not before
    status: TEXT                   a status bar message
    amcp: LINE                     sent to the server (not the polling)
    tabs: A * / B                  the rundown tabs, when they changed (* = in front)
    xml N: - LINE / + LINE         tab N's rundown XML, the lines that changed
    xml N: -R +A lines, K items    the same when more than BIG_DIFF lines changed
    used N: 0,2.1                  tab N's rows drawn as used, when that changed
    compact N: yes                 tab N's rows in Compact View, when that changed
    selected: 1,2,3 -> 0           the rows selected in the tab in front, when changed
    db: - ROW / + ROW              database rows that changed
    focus: AREA                    where the keyboard focus is after
    title: TEXT                    the window title, when it changed
    fullscreen: yes                when it changed
    quit: yes                      the client quit
"""

import re

HEADER = """# Every main-menu command and hotkey in every state, as the original client
# (inkvolcano/casparcg-client) does it: oracle/command_states/build.sh writes
# this file, crates/caspar-client/tests/e2e/command_states.rs checks the Rust
# window against it. Format: oracle/command_states/transcript.py.
"""

# Database rows that change on their own (window geometry, the last start)
# and say nothing about the command.
VOLATILE_CONFIG = ("WindowGeometry", "WindowState", "Splitter", "LastStart", "PanelLayout", "OscControlPort",
                   "OscMonitorPort", "OscWebSocketPort", "SheetCachePort")


# A rundown XML change longer than this is written as counts.
BIG_DIFF = 24


def changed(before, after):
    """The lines between the common start and end: (removed, added)."""
    start = 0
    while start < len(before) and start < len(after) and before[start] == after[start]:
        start += 1
    end = 0
    while (end < len(before) - start and end < len(after) - start
           and before[len(before) - 1 - end] == after[len(after) - 1 - end]):
        end += 1
    return before[start:len(before) - end], after[start:len(after) - end]


def focus_area(text):
    """main|panel|class|objectName -> a place both clients can name."""
    parts = text.split("|")
    if len(parts) != 4:
        return "none"
    top, panel, cls, name = parts
    if top != "main":
        return "window " + top
    if panel == "widgetRundown":
        if cls.endswith("TreeBaseWidget") or name == "treeWidgetRundown":
            return "rundown"
        if cls == "QLineEdit":
            return "rundown search"
        return "rundown " + (name or cls)
    if panel.startswith("widget"):
        return panel[len("widget"):].lower()
    return "other " + (name or cls)


def db_row(row):
    """A row without its Id: the two clients number new rows from where
    their own first start left the table."""
    return re.sub(r"^(\w+): Id=\d+ ", r"\1: ", row)


def db_row_volatile(row):
    if row.startswith("Configuration: "):
        return any(" Name=%s " % v in row + " " for v in VOLATILE_CONFIG)
    return False


def block(state, command, raw, home):
    def values(key):
        return [v.replace(home, "@HOME@") for k, v in raw if k == key]

    def one(key, default=""):
        v = values(key)
        return v[0] if v else default

    out = ["== %s | %s" % (state, command)]
    if not raw:
        out.append("error: no result")
        return "\n".join(out) + "\n\n"
    if one("error"):
        out.append("error: " + one("error"))
    if one("enabled") == "no":
        out.append("enabled: no")
    if one("checked.before"):
        out.append("checked: %s -> %s" % (one("checked.before"), one("checked.after", "?")))
    for m in values("modal"):
        title, _, text = m.partition(" | ")
        title = title.rsplit(" (", 1)[0]
        out.append("modal: " + title + (" | " + text if text else ""))
    before_windows = [w.rsplit(" (", 1)[0] for w in values("before.window")]
    for w in values("after.window"):
        w = w.rsplit(" (", 1)[0]
        if w in before_windows:
            before_windows.remove(w)
        else:
            out.append("window: " + w)
    for s in values("status"):
        out.append("status: " + s)
    for a in values("amcp"):
        if not a.startswith(("VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL")):
            out.append("amcp: " + a)
    tabs_before, tabs_after = values("before.tab"), values("after.tab")
    if tabs_before != tabs_after:
        out.append("tabs: " + " / ".join(tabs_after))
    xml_before, xml_after = values("before.xml"), values("after.xml")
    for n in range(max(len(xml_before), len(xml_after))):
        b = xml_before[n].split("\\n") if n < len(xml_before) else []
        a = xml_after[n].split("\\n") if n < len(xml_after) else []
        removed, added = changed(b, a)
        if len(removed) + len(added) > BIG_DIFF:
            out.append("xml %d: -%d +%d lines, %d items" % (n + 1, len(removed), len(added),
                                                          sum(1 for l in a if l.strip() == "<item>")))
            continue
        for l in removed:
            out.append("xml %d: - %s" % (n + 1, l.strip()))
        for l in added:
            out.append("xml %d: + %s" % (n + 1, l.strip()))
    for key in ("used", "compact"):
        b, a = values("before." + key), values("after." + key)
        for n in range(len(a)):
            # A new tab: only when it has something to say.
            if (n < len(b) and b[n] != a[n]) or (n >= len(b) and a[n] not in ("", "no")):
                out.append("%s %d: %s" % (key, n + 1, a[n] or "-"))
    sel_b = current_selected(raw, "before")
    sel_a = current_selected(raw, "after")
    if sel_b != sel_a:
        out.append("selected: %s -> %s" % (sel_b or "-", sel_a or "-"))
    db_b = [db_row(r) for r in values("before.db") if not db_row_volatile(r)]
    db_a = [db_row(r) for r in values("after.db") if not db_row_volatile(r)]
    removed, added = changed(db_b, db_a)
    for r in removed:
        out.append("db: - " + r)
    for r in added:
        out.append("db: + " + r)
    if one("quit"):
        out.append("quit: yes")
    else:
        out.append("focus: " + focus_area(one("after.focus")))
        if one("before.title") != one("after.title"):
            # The build number is the release's own (Rust continues from
            # 322): only the rest of the title is compared.
            out.append("title: " + re.sub(r" build [0-9]+", " build N", one("after.title")))
        if one("before.fullscreen") != one("after.fullscreen"):
            out.append("fullscreen: " + one("after.fullscreen"))
    return "\n".join(out) + "\n\n"


def current_selected(raw, when):
    """The selection of the tab in front (the tab line ending in " *")."""
    tab = -1
    current = None
    for k, v in raw:
        if k == when + ".tab":
            tab += 1
            if v.endswith(" *"):
                current = tab
        if k == when + ".selected" and tab == current:
            return v
    return None
