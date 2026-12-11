#!/usr/bin/env python3
"""Write fixture.xml, the one rundown both clients open for the rundown
panel's visual parity shots (docs/visual/rundown.md).

    python3 tests/visual/rundown/make_fixture.py

Every item type at its defaults comes from the compatibility corpus
(crates/caspar-commands/tests/compat/rundowns/defaults.xml, written by the C++
client); this script only names the rows, points them at the fake server,
and sets what the shots need to show: colours, Auto Play, Loop, GPI, trigger
banks, durations, a row on a server that does not exist, two groups (one
open, one closed) and a hard out for the timing bar.
"""
import copy
import os
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
DEFAULTS = os.path.join(ROOT, "crates", "caspar-commands", "tests", "compat", "rundowns", "defaults.xml")

# type -> (label, name, overrides)
ROWS = [
    ("MOVIE", "Opener", "AMB", {"autoplay": "true", "allowgpi": "true", "triggerbank": "2", "color": "rgba(0, 150, 136, 128)"}),
    ("STILL", "Card", "CG1080I50", {"videolayer": "20"}),
    ("TEMPLATE", "Lower third", "CASPAR_TEXT", {"videolayer": "30", "duration": "125"}),
    ("SEPARATOR", "Part two", "", {"color": "rgba(150, 25, 25, 160)"}),
    ("AUDIO", "Bed", "AMB", {"loop": "true"}),
    ("IMAGESCROLLER", "Credits", "CG1080I50", {}),
    ("HTML", "Web page", "https://example.org", {}),
    ("DECKLINKINPUT", "Camera 1", "", {}),
    ("NDIINPUT", "Remote guest", "", {}),
    ("FILERECORDER", "Record", "", {}),
    ("SOLIDCOLOR", "Red", "", {"videolayer": "5"}),
    ("ROUTECHANNEL", "Route channel", "", {}),
    ("ROUTEVIDEOLAYER", "Route layer", "", {}),
    ("BLENDMODE", "Blend mode", "", {}),
    ("BRIGHTNESS", "Brightness", "", {}),
    ("CONTRAST", "Contrast", "", {}),
    ("SATURATION", "Saturation", "", {}),
    ("LEVELS", "Levels", "", {}),
    ("CHROMAKEY", "Chroma key", "", {}),
    ("KEYER", "Keyer", "", {}),
    ("OPACITY", "Opacity", "", {}),
    ("VOLUME", "Volume", "", {}),
    ("FILL", "Fill", "", {}),
    ("CLIP", "Clip", "", {}),
    ("CROP", "Crop", "", {}),
    ("PERSPECTIVE", "Perspective", "", {}),
    ("ROTATION", "Rotation", "", {}),
    ("ANCHOR", "Anchor", "", {}),
    ("GRID", "Grid", "", {}),
    ("COMMIT", "Commit", "", {}),
    ("RESET", "Reset", "", {}),
    ("CLEAROUTPUT", "Clear output", "", {}),
    ("FADETOBLACK", "Fade to black", "", {}),
    ("PRINT", "Print", "", {}),
    ("CUSTOMCOMMAND", "Custom command", "", {}),
    ("PLAYOUTCOMMAND", "Playout command", "", {}),
    ("GPIOUTPUT", "GPI output", "", {}),
    ("OSCOUTPUT", "OSC output", "", {}),
    ("HTTPGET", "HTTP GET", "", {}),
    ("HTTPPOST", "HTTP POST", "", {}),
    ("SHELLCOMMAND", "Shell command", "", {}),
    ("AUTOPLAYGATEWAY", "Auto play gateway", "", {}),
    ("FOCUSGATEWAY", "Focus gateway", "", {}),
    ("COMMANDGATEWAY", "Command gateway", "", {}),
    ("STOPAUTOLOOPS", "Stop auto-loops", "", {}),
]
OFFLINE = ("MOVIE", "Backup clip", "AMB", {"devicename": "Backup"})
OPEN_GROUP = ("Open group", {"autoplay": "true", "color": "rgba(100, 80, 180, 128)"},
              [("MOVIE", "In group: clip", "AMB", {"autoplay": "true"}),
               ("TEMPLATE", "In group: name", "CASPAR_TEXT", {"videolayer": "30"}),
               ("STILL", "In group: card", "CG1080I50", {"videolayer": "20"})])
# Item 377's states, right under the open group so they show on opening: an
# Auto-Loop still (the C++ client arms it on open, the Rust one on Play), a
# label longer than the row, and a clip the server does not have.
STATE_ROWS = [
    ("STILL", "Looping card", "CG1080I50", {"videolayer": "40", "autoloop": "true", "autoloopdelay": "5"}),
    ("MOVIE", "A label far longer than any rundown row is wide, to see where each client cuts it off: "
              "the end of this sentence should never be visible in either client at this window size, "
              "not at 100 % and not at 250 %, in any of the three themes", "AMB",
     {"videolayer": "50"}),
    ("MOVIE", "Missing clip", "NOT_ON_SERVER", {"videolayer": "60"}),
]
CLOSED_GROUP = ("Closed group", {"expanded": "false", "triggerbank": "1"},
                [("STILL", "Hidden still", "CG1080I50", {}),
                 ("MOVIE", "Hidden clip", "AMB", {})])


def set_text(item, tag, value):
    el = item.find(tag)
    if el is None:
        el = ET.SubElement(item, tag)
    el.text = value


def main():
    source = ET.parse(DEFAULTS).getroot()
    templates = {i.findtext("type"): i for i in source.findall("item")}

    def row(kind, label, name, extra):
        item = copy.deepcopy(templates[kind])
        set_text(item, "devicename", "Server")
        set_text(item, "label", label)
        set_text(item, "name", name)
        for k, v in extra.items():
            set_text(item, k, v)
        return item

    def group(label, extra, rows):
        item = copy.deepcopy(templates["GROUP"])
        set_text(item, "label", label)
        set_text(item, "expanded", "true")
        for k, v in extra.items():
            set_text(item, k, v)
        items = item.find("items")
        for r in rows:
            items.append(row(*r))
        return item

    root = ET.Element("items")
    ET.SubElement(root, "allowremotetriggering").text = "false"
    ET.SubElement(root, "hardout").text = "21:00:00"
    root.append(group(*OPEN_GROUP))
    for r in STATE_ROWS:
        root.append(row(*r))
    for r in ROWS:
        root.append(row(*r))
    root.append(row(*OFFLINE))
    root.append(group(*CLOSED_GROUP))
    ET.indent(root, "    ")
    with open(os.path.join(HERE, "fixture.xml"), "w", encoding="utf-8") as f:
        f.write('<?xml version="1.0" encoding="UTF-8"?>\n')
        f.write(ET.tostring(root, encoding="unicode"))
        f.write("\n")


if __name__ == "__main__":
    main()
