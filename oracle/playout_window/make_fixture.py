#!/usr/bin/env python3
"""Write the playout-window matrix: a rundown with one row of every item type
and the scenario that plays every action on every row from the window.

    make_fixture.py

Writes crates/caspar-e2e/tests/fixtures/playout_window.{xml,scenario}. The
rows come from crates/caspar-commands/tests/compat/rundowns/defaults.xml (one
item of each of the 46 types, every property at its default, as the C++
client saves it), moved to the scripted server, each on its own layer, with
GPI allowed, and with media the fake server lists. Re-running this script is
deterministic; commit the outputs together with the transcript captured from
the C++ client (build.sh).
"""
import os
import sys
import re

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
DEFAULTS = os.path.join(ROOT, "crates", "caspar-commands", "tests", "compat", "rundowns", "defaults.xml")
FIXTURES = os.path.join(ROOT, "crates", "caspar-e2e", "tests", "fixtures")

# Every action, in Playout menu order, with the key that triggers it
# (RundownTreeWidget::executePlayoutCommand), its /control/ OSC address
# (Common/Global.h) and its default GPI input (Core/Sql/Schema.sql GpiPort rows).
ACTIONS = [
    ("Stop", "F1", "stop", 0),
    ("Play", "F2", "play", 1),
    ("Load", "F3", "load", 4),
    ("Pause / Resume", "F4", "pause", 3),
    ("Next", "F5", "next", 5),
    ("Update", "F6", "update", 6),
    ("Invoke", "F7", "invoke", 7),
    ("Preview", "F8", "preview", 8),
    ("Clear", "F10", "clear", 9),
    ("Clear Video Layer", "F11", "clearvideolayer", 10),
    ("Clear Channel", "F12", "clearchannel", 11),
    ("Play Now", "shift+F2", "playnow", 2),
]

# The order every row is put through: load first, play, pause and resume,
# the template verbs, preview, stop, play now, then the clears.
ORDER = ["Load", "Play", "Pause / Resume", "Pause / Resume", "Next", "Update", "Invoke",
         "Preview", "Stop", "Play Now", "Clear", "Clear Video Layer", "Clear Channel"]

MEDIA = {"MOVIE": "AMB", "AUDIO": "AMB", "STILL": "CG1080I50", "TEMPLATE": "CASPAR_TEXT",
         "IMAGESCROLLER": "CG1080I50"}

CUSTOM = {"stopCommand": "CUSTOM STOP", "playCommand": "CUSTOM PLAY", "loadCommand": "CUSTOM LOAD",
          "pauseCommand": "CUSTOM PAUSE", "nextCommand": "CUSTOM NEXT", "updateCommand": "CUSTOM UPDATE",
          "invokeCommand": "CUSTOM INVOKE", "previewCommand": "CUSTOM PREVIEW", "clearCommand": "CUSTOM CLEAR",
          "clearVideolayerCommand": "CUSTOM CLEARVIDEOLAYER", "clearChannelCommand": "CUSTOM CLEARCHANNEL"}

# Gateways move the selection; they go last so a jump cannot skip a row.
LAST = ["AUTOPLAYGATEWAY", "FOCUSGATEWAY", "COMMANDGATEWAY"]


def set_tag(item, tag, value):
    new, n = re.subn(r"<%s>[^<]*</%s>" % (tag, tag), "<%s>%s</%s>" % (tag, value, tag), item, count=1)
    return new if n else item


def child(kind, name, layer, label):
    return ("""            <item>
                <type>%s</type>
                <devicename>Server</devicename>
                <label>%s</label>
                <name>%s</name>
                <channel>1</channel>
                <videolayer>%d</videolayer>
                <allowgpi>true</allowgpi>
            </item>""" % (kind, label, name, layer))


def timing_rows(frames=False):
    """Rows for delays, durations, auto-play and auto-loop.

    With frames, the times are in frames (DelayType Frames) for a 59.94
    channel: 30 frames is 500 ms there and 1200 ms on a 25 fps one."""
    t = (lambda ms: round(ms * 0.06)) if frames else (lambda ms: ms)
    def still(label, layer, delay, duration, autoplay="false"):
        return """    <item>
        <type>STILL</type>
        <devicename>Server</devicename>
        <label>%s</label>
        <name>CG1080I50</name>
        <channel>1</channel>
        <videolayer>%d</videolayer>
        <delay>%d</delay>
        <duration>%d</duration>
        <allowgpi>true</allowgpi>
        <autoplay>%s</autoplay>
    </item>""" % (label, layer, delay, duration, autoplay)

    def group(label, children, autoplay, autoloop="false", loop="false"):
        return """    <item>
        <type>GROUP</type>
        <label>%s</label>
        <expanded>false</expanded>
        <allowgpi>true</allowgpi>
        <autoplay>%s</autoplay>
        <loop>%s</loop>
        <autoloop>%s</autoloop>
        <autoloopdelay>1</autoloopdelay>
        <items>
%s
        </items>
    </item>""" % (label, autoplay, loop, autoloop, "\n".join(children))

    def nested(label, layer, delay, duration, autoplay):
        return "    " + still(label, layer, delay, duration, autoplay).replace("\n", "\n    ")

    rows = [
        ("Delayed still: 600 ms delay, 1000 ms duration", still("Delayed", 70, t(600), t(1000))),
        ("Auto-play group: three stills of 500 ms", group("Chain", [
            nested("Chain 1", 71, 0, t(500), "true"),
            nested("Chain 2", 72, t(200), t(500), "true"),
            nested("Chain 3", 73, 0, t(500), "true")], "true")),
        ("Stopper: a still without auto-play, so the chain ends here", still("Stopper", 76, 0, 0)),
        # With frames the looping group's stills keep their 400: what the
        # clients make of a duration there is the point (see playout-window.md).
        ("Looping auto-play group: two stills of 400 ms, loop", group("Loop", [
            nested("Loop 1", 74, 0, 400, "true"),
            nested("Loop 2", 75, 0, 400, "true")], "true", loop="true")),
    ]
    return rows


# The same matrix again with the preview redirect on (PVW, Ctrl+P): a server
# with a 25 fps channel 1 and a 59.94 fps preview channel 2, a shadow server
# on an address of its own with one channel, and delays in frames.
PVW_SETTINGS = ["set formats 1080i5000,720p5994", "set preview-channel 2", "set shadow on",
                "set shadow-address 127.0.0.2", "set shadow-formats 1080i5000",
                "set delay-type Frames"]


def main(pvw=False):
    name = "playout_window_pvw" if pvw else "playout_window"
    text = open(DEFAULTS, encoding="utf-8").read()
    items = re.findall(r"    <item>\n.*?\n    </item>", text, re.S)
    by_type = {}
    for it in items:
        by_type[re.search(r"<type>(.*?)</type>", it).group(1)] = it
    order = [t for t in by_type if t not in LAST] + LAST

    rows = []
    for i, kind in enumerate(order):
        it = by_type[kind]
        layer = 10 + i
        it = set_tag(it, "label", kind.title())
        it = set_tag(it, "videolayer", str(layer))
        it = set_tag(it, "allowgpi", "true")
        if kind != "GROUP":
            it = set_tag(it, "devicename", "Server")
        if kind in MEDIA:
            it = set_tag(it, "name", MEDIA[kind])
        if kind == "CUSTOMCOMMAND":
            for tag, value in CUSTOM.items():
                it = set_tag(it, tag, value)
        if kind == "PLAYOUTCOMMAND":
            # Play would press Play on its own row again.
            it = set_tag(it, "playoutcommand", "Stop")
        if kind == "GROUP":
            it = it.replace("<items/>", "<items>\n%s\n%s\n        </items>" % (
                child("STILL", "CG1080I50", 60, "Group still"), child("MOVIE", "AMB", 61, "Group movie")))
        rows.append((kind, it))

    timing = timing_rows(frames=pvw)
    xml = ['<?xml version="1.0" encoding="UTF-8"?>', "<items>",
           "    <allowremotetriggering>true</allowremotetriggering>"]
    xml += [it for _, it in rows]
    xml += [it for _, it in timing]
    xml.append("</items>")
    with open(os.path.join(FIXTURES, name + ".xml"), "w", encoding="utf-8") as f:
        f.write("\n".join(xml) + "\n")

    keys = {a: k for a, k, _, _ in ACTIONS}
    oscs = {a: o for a, _, o, _ in ACTIONS}
    gpis = {a: g for a, _, _, g in ACTIONS}
    out = ["# Generated by oracle/playout_window/make_fixture.py: do not edit.",
           "# Every action on every row of playout_window.xml, from the keys, the GPI",
           "# box (the default bindings, one input per action) and OSC /control/.",
           "# Verbs beyond smoke.scenario's: select <row> (Home, then Down row times),",
           "# pulse <input> (the box reports the input high, then low), mark (the next",
           "# step's lines and those after it carry their time from that step, to the",
           "# nearest 100 ms, until unmark).",
           "set gpi-inputs 12",
           "set settle 450"]
    if pvw:
        out += ["# Every action with the preview redirect on: Ctrl+P (HotkeyTogglePreview).",
                "# Times in frames, on the preview channel's 59.94 fps."] + PVW_SETTINGS
        out += ["", "key ctrl+p"]
    out.append("")
    for source in ("key", "gpi", "osc"):
        out.append("# ---- from %s" % {"key": "the keys", "gpi": "the GPI box", "osc": "OSC /control/"}[source])
        for row, (kind, _) in enumerate(rows):
            out.append("select %d  # %s" % (row, kind))
            for action in ORDER:
                if source == "key":
                    out.append("key %s" % keys[action])
                elif source == "gpi":
                    out.append("pulse %d" % gpis[action])
                else:
                    out.append("osc /control/%s 1" % oscs[action])
        out.append("")
    out.append("# ---- timing: delays, durations, auto-play, auto-loop")
    for i, (what, _) in enumerate(timing):
        out.append("select %d  # %s" % (len(rows) + i, what))
        out.append("mark")
        out.append("key F2")
        out.append("wait %d" % (5000 if pvw else 3000))
        out.append("unmark")
        out.append("key F1")
        out.append("key F12")
    with open(os.path.join(FIXTURES, name + ".scenario"), "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(pvw="--pvw" in sys.argv)
