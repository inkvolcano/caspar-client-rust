#!/usr/bin/env python3
"""Writes crates/caspar-rundown-tabs/tests/golden/clipboard.cases from the
rundown compatibility corpus (crates/caspar-commands/tests/compat).

    python3 oracle/rundown_tabs/gen_cases.py

Each case is `=== <name> copy|linked <row> <row> ...` and a rundown; see
clipboard_oracle.cpp.
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
COMPAT = os.path.join(ROOT, "crates", "caspar-commands", "tests", "compat")
OUT = os.path.join(ROOT, "crates", "caspar-rundown-tabs", "tests", "golden", "clipboard.cases")


def read(relative):
    with open(os.path.join(COMPAT, relative), encoding="utf-8") as f:
        text = f.read()
    # The case format is line based; the corpus files have no "=== " lines.
    assert "\n=== " not in text
    return text.rstrip("\n")


everything = read("rundowns/everything.xml")
defaults = read("rundowns/defaults.xml")
clones = read("edited/clone-links.xml")
deep = read("edited/groups-three-deep.xml")

# A small rundown whose rows have no clone group ids yet.
plain = """<items>
<item><type>MOVIE</type><devicename>srv</devicename><label>one</label><name>AMB</name><channel>1</channel><videolayer>10</videolayer><color>Transparent</color><timecode>00:00:10:00</timecode></item>
<item><type>STILL</type><devicename>srv</devicename><label>two</label><name>CARD</name><channel>1</channel><videolayer>20</videolayer><color>Sienna</color></item>
<item><type>GROUP</type><label>pair</label><expanded>true</expanded><items><item><type>TEMPLATE</type><devicename>srv</devicename><label>three</label><name>CASPAR_TEXT</name><channel>1</channel><videolayer>30</videolayer></item><item><type>AUDIO</type><devicename>srv</devicename><label>four</label><name>BEEP</name><channel>1</channel><videolayer>40</videolayer></item></items></item>
<item><type>SEPARATOR</type><devicename>srv</devicename><label>five</label><name></name><channel>1</channel><videolayer>10</videolayer></item>
</items>"""

cases = []


def case(name, op, rows, rundown):
    cases.append("=== %s %s %s\n%s" % (name, op, " ".join(rows), rundown))


all46 = [str(i) for i in range(46)]
case("copy-every-type", "copy", all46, everything)
case("copy-every-type-defaults", "copy", all46, defaults)
case("copy-group-with-46-children", "copy", ["45"], everything)
case("copy-in-selection-order", "copy", ["3", "0", "2"], plain)
case("copy-group-then-its-child", "copy", ["2", "2.1"], plain)
case("copy-child-then-its-group", "copy", ["2.0", "2"], plain)
case("copy-child-only", "copy", ["2.1"], plain)
case("copy-children-of-two-places", "copy", ["2.1", "0", "2.0"], plain)
case("copy-nothing", "copy", [], plain)
case("copy-clone-links", "copy", ["0", "1", "2"], clones)
case("copy-three-deep", "copy", ["0"], deep)
case("linked-plain-rows", "linked", ["0", "1"], plain)
case("linked-reverse-order", "linked", ["1", "0"], plain)
case("linked-group", "linked", ["2"], plain)
case("linked-group-and-child", "linked", ["2", "2.0"], plain)
case("linked-child-then-group", "linked", ["2.1", "2"], plain)
case("linked-child-only", "linked", ["2.0"], plain)
case("linked-rows-with-ids", "linked", ["0", "14", "45"], everything)
case("linked-clone-links", "linked", ["0", "1", "2"], clones)
case("linked-nothing", "linked", [], plain)

with open(OUT, "w", encoding="utf-8") as f:
    f.write("\n".join(cases) + "\n")
print("wrote", os.path.relpath(OUT, ROOT), len(cases), "cases")
