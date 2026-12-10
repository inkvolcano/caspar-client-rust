#!/usr/bin/env python3
"""Writes the widget that has keyboard focus, as a screen reader sees it.

Listens to AT-SPI focus events (Qt with QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1,
the Rust client through AccessKit) and rewrites one JSON file on each:

    {"role": "tree", "name": "Rundown", "x": 372, "y": 142, "w": 880, "h": 800, "n": 17}

`n` counts the focus events, so a reader can tell a new event from an old
one. keyboard_show.py runs this with a Python that has pyatspi (python3-gi
is built for the system Python only).

    focus_watch.py /tmp/focus.json
"""

import json
import os
import sys

import pyatspi

OUT = sys.argv[1]
COUNT = [0]


def on_focus(event):
    if not event.detail1:
        return
    source = event.source
    COUNT[0] += 1
    try:
        box = source.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        record = {'role': source.getRoleName(), 'name': source.name or '',
                  'x': box.x, 'y': box.y, 'w': box.width, 'h': box.height}
    except Exception as error:  # the widget went away while we asked
        record = {'role': '?', 'name': str(error), 'x': -1, 'y': -1, 'w': 0, 'h': 0}
    record['n'] = COUNT[0]
    temporary = OUT + '.tmp'
    with open(temporary, 'w', encoding='utf-8') as f:
        json.dump(record, f)
    os.replace(temporary, OUT)


pyatspi.Registry.registerEventListener(on_focus, 'object:state-changed:focused')
pyatspi.Registry.start()
