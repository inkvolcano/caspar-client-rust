#!/usr/bin/env python3
"""Writes the row text cases (work item 411) for the autoplay oracle.

    python3 -I oracle/row_text/make_cases.py > crates/caspar-ui/tests/golden/row_text.cases

Every item type, from the rundowns the C++ client wrote for the rundown
compatibility test (crates/caspar-commands/tests/compat/rundowns/types): its
two rows as saved (edge values: a missing server, Unicode, spaces, negative
numbers, disabled), plus a third row made from the first that can play on
the oracle's server ("Studio A", channel 1, layer 10, a 10 s clip). The third
row goes through every playout state, and a `texts` step after each one
writes what every row shows. The movie, audio, still, template, group and
File Recorder cases are run again under each setting that changes a row's
text (delay and duration units, duration format, counting time down, drop
frame notation, no in and out points), and the movie also with Seek and
Length (In/Out) and with Loop.

The format is oracle/autoplay/README.md's, with the `config` and `texts`
lines added for this item.
"""

import copy
import os
import sys
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
TYPES = os.path.join(HERE, "..", "..", "crates", "caspar-commands", "tests", "compat", "rundowns", "types")

# Settings every case starts from (the rows read them when the rundown opens).
DEFAULTS = [
    ("DurationFormat", "HumanReadable"),
    ("ReverseOscTime", "false"),
    ("UseDropFrameNotation", "false"),
    ("DisableInAndOutPoints", "false"),
]

MEDIA = {"MOVIE", "AUDIO", "STILL", "IMAGESCROLLER", "TEMPLATE", "HTML"}

# The playout states: (action or None, ms after the previous step). A
# `texts` follows each, late enough for the OSC batches (every 200 ms) and
# the rows' own half-second reloads to have happened.
STATES = [
    (None, 500),
    ("load", 100),
    ("play", 500),
    ("pause", 500),
    ("pause", 500),
    ("stop", 500),
    ("play", 500),
    ("next", 500),
    ("clear", 500),
]


def text(element, tag, value):
    node = element.find(tag)
    if node is None:
        node = ET.SubElement(element, tag)
    node.text = value


def playable(item, overrides):
    row = copy.deepcopy(item)
    type_name = row.findtext("type")
    if row.find("devicename") is not None:
        text(row, "devicename", "Studio A")
    text(row, "label", "Playable " + type_name.lower())
    text(row, "channel", "1")
    text(row, "videolayer", "10")
    text(row, "disabled", "false")
    # Not a linked clone of the first row (it would follow that row's
    # Disabled) and in no trigger bank, so it plays like any row.
    text(row, "triggerbank", "0")
    for tag in ("fireat", "referenceimage", "clonegroupid"):
        node = row.find(tag)
        if node is not None:
            row.remove(node)
    if type_name in MEDIA:
        text(row, "name", "CLIPS/M_250")
    if row.find("seek") is not None:
        text(row, "seek", "0")
        text(row, "length", "0")
    if row.find("loop") is not None and type_name != "GROUP":
        text(row, "loop", "false")
    for tag, value in overrides.items():
        text(row, tag, value)
    return row


def no_auto_loops(root):
    # The original arms Auto-Loop rows when a rundown opens and the port
    # starts them on Play (onair/autoloop-on-open, decided): no row loops by
    # itself here.
    for node in root.iter("autoloop"):
        node.text = "false"


def rundown(type_name, overrides):
    tree = ET.parse(os.path.join(TYPES, type_name + ".xml"))
    root = tree.getroot()
    items = root.findall("item")
    rows = list(items)
    root.append(playable(rows[0], overrides))
    no_auto_loops(root)
    return '<?xml version="1.0" encoding="UTF-8"?>' + ET.tostring(root, encoding="unicode").replace("\n", "")


def case(name, type_name, units=("Frames", "Frames"), config=(), overrides=None):
    xml = rundown(type_name, overrides or {})
    lines = [f"case {name}", f"units {units[0]} {units[1]}"]
    settings = dict(DEFAULTS)
    settings.update(dict(config))
    for key, value in settings.items():
        lines.append(f"config {key} {value}")
    lines.append(f"xml {xml}")
    at = 0
    target = "2"
    for action, after in STATES:
        at += after
        if action is not None:
            lines.append(f"at {at} {action} {target}")
            at += 300
        lines.append(f"at {at} texts")
    lines.append(f"end {at + 100}")
    return "\n".join(lines)


def main():
    types = sorted(f[:-4] for f in os.listdir(TYPES) if f.endswith(".xml"))
    out = []
    for type_name in types:
        out.append(case(f"type-{type_name}", type_name))
    timed = ["MOVIE", "AUDIO", "STILL", "TEMPLATE", "GROUP", "FILERECORDER"]
    variants = [
        ("ms", ("Milliseconds", "Milliseconds"), ()),
        ("timecode", ("Frames", "Frames"), (("DurationFormat", "Timecode"),)),
        ("reverse", ("Frames", "Frames"), (("ReverseOscTime", "true"),)),
        ("dropframe", ("Frames", "Frames"), (("UseDropFrameNotation", "true"),)),
        ("noinout", ("Frames", "Frames"), (("DisableInAndOutPoints", "true"),)),
    ]
    for type_name in timed:
        for suffix, units, config in variants:
            out.append(case(f"{suffix}-{type_name}", type_name, units, config))
    out.append(case("inout-MOVIE", "MOVIE", overrides={"seek": "50", "length": "100"}))
    out.append(case("inout-reverse-MOVIE", "MOVIE", config=(("ReverseOscTime", "true"),),
                    overrides={"seek": "50", "length": "100"}))
    out.append(case("loop-MOVIE", "MOVIE", overrides={"loop": "true"}))
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
