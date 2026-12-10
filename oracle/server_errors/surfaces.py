#!/usr/bin/env python3
"""What one client window shows that a failed server reply could change, read
over AT-SPI (the client is the one with the given process id).

    surfaces.py PID

Prints one line per thing on screen, sorted, so two dumps can be diffed:

- `window: <title>` every top-level window besides the main one (message
  boxes and dialogs), followed by `window: <title> | <text>` for its texts,
- `text: <text>`    any other text (status bar included) that names a failure code (400-599) or
  shows a reply header as data (`200 TLS OK` as a template name), a
  FAILED/ERROR reply, the `_media` advice or a lost connection, with
  ` | tip: <tooltip>` when it has one.

Needs pyatspi, which is built for the system Python (python3.12 here), an
AT-SPI bus, and the client started with accessibility on (Qt:
QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1; egui: the bus's ScreenReaderEnabled).
"""
import re
import sys

import pyatspi

FAILURE = re.compile(r"\b[45]\d\d\b|\b20[0-2] [A-Z ]*OK\b|FAILED|ERROR|_media|[Dd]isconnected|[Nn]ot connected|[Rr]efus|[Ff]ail")
MAIN = "CasparCG Client"


def texts(acc):
    """The node's own name, text and value, without repeats."""
    out = []
    try:
        if acc.name:
            out.append(acc.name)
    except Exception:
        return out
    try:
        t = acc.queryText()
        value = t.getText(0, t.characterCount)
        if value and value not in out:
            out.append(value)
    except Exception:
        pass
    try:
        v = acc.queryValue()
        text = getattr(v, "text", None)
        if text and text not in out:
            out.append(text)
    except Exception:
        pass
    return [" ".join(x.split()) for x in out if x.strip()]


def description(acc):
    try:
        return " ".join((acc.description or "").split())
    except Exception:
        return ""


def walk(acc, depth, window, out, seen):
    if acc is None or depth > 60:
        return
    try:
        role = acc.getRoleName()
    except Exception:
        return
    own = texts(acc)
    # A top-level window other than the main one (Qt: message boxes and
    # dialogs), or a window inside the main one (egui draws its dialogs and
    # message boxes in the main window).
    if (depth == 1 and role in ("frame", "dialog", "alert", "window", "file chooser")) \
            or (depth > 1 and role in ("dialog", "alert", "window")):
        title = own[0] if own else ""
        if depth == 1 and (not title or title.startswith(MAIN)):
            window = None
        else:
            window = title or role
            out.add("window: %s" % window)
    for text in own:
        if window:
            out.add("window: %s | %s" % (window, text))
        elif FAILURE.search(text) and text not in seen:
            tip = description(acc)
            out.add("text: %s%s" % (text, " | tip: %s" % tip if tip and tip != text else ""))
    try:
        count = acc.childCount
    except Exception:
        return
    for i in range(count):
        try:
            child = acc.getChildAtIndex(i)
        except Exception:
            continue
        walk(child, depth + 1, window, out, seen)


def main():
    pid = int(sys.argv[1])
    desktop = pyatspi.Registry.getDesktop(0)
    out = set()
    for i in range(desktop.childCount):
        app = desktop.getChildAtIndex(i)
        try:
            if app is None or app.get_process_id() != pid:
                continue
        except Exception:
            continue
        walk(app, 0, None, out, set())
    print("\n".join(sorted(out)))


if __name__ == "__main__":
    main()
