#!/usr/bin/env python3
"""Write the follow-up playout-window scenario: what the matrix
(make_fixture.py) cannot show.

    make_more.py

Writes crates/caspar-e2e/tests/fixtures/playout_window_more.{xml,scenario}:

- a preview channel on the server (channel 2), with every action on a still,
  a movie and a template, so Preview (F8) has somewhere to go;
- the server's OSC for a playing movie (framerate, clip, name, time to the
  client's monitor port), for a movie that hands over to the next row with
  Auto Play, and a movie with its own Auto-Loop;
- the side channels: GPI Output (what the client writes to the GPI box),
  OSC Output (to a UDP port the driver listens on), HTTP GET and POST (to an
  HTTP server of the driver) and Shell Command (a line appended to a file);
- a shadow server, so every line written to the server shows up again as
  `shadow:`.
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "crates", "caspar-e2e", "tests", "fixtures")

from make_fixture import ORDER  # noqa: E402

KEYS = {"Stop": "F1", "Play": "F2", "Load": "F3", "Pause / Resume": "F4", "Next": "F5", "Update": "F6",
        "Invoke": "F7", "Preview": "F8", "Clear": "F10", "Clear Video Layer": "F11",
        "Clear Channel": "F12", "Play Now": "shift+F2"}


def item(kind, label, layer, extra="", device="Server", name=""):
    return """    <item>
        <type>%s</type>
        <devicename>%s</devicename>
        <label>%s</label>
        <name>%s</name>
        <channel>1</channel>
        <videolayer>%d</videolayer>
        <allowgpi>true</allowgpi>
%s    </item>""" % (kind, device, label, name, layer, extra)


TEMPLATE_DATA = """        <templatedata>
            <componentdata>
                <id>f0</id>
                <value>Jane Doe</value>
            </componentdata>
        </templatedata>
"""

ROWS = [
    # (what, xml, how it is played)
    ("Still with a preview channel", item("STILL", "Card", 10, name="CG1080I50"), "actions"),
    ("Movie with a preview channel", item("MOVIE", "Clip", 11, name="AMB"), "actions"),
    ("Template with a preview channel", item("TEMPLATE", "Name", 12, TEMPLATE_DATA, name="CASPAR_TEXT"), "actions"),
    ("Movie that hands over with Auto Play", item("MOVIE", "Opener", 13, "        <autoplay>true</autoplay>\n",
                                                   name="AMB"), "autoplay"),
    ("Second movie, Auto Play", item("MOVIE", "Second", 22, "        <autoplay>true</autoplay>\n",
                                     name="GO1080P25"), "actions"),
    ("Still after them, Auto Play, 50 frames", item("STILL", "After", 14,
                                                    "        <autoplay>true</autoplay>\n"
                                                    "        <duration>50</duration>\n",
                                                    name="CG1080I50"), "actions"),
    ("Movie with its own Auto-Loop, 1 s", item("MOVIE", "Looper", 15,
                                               "        <autoloop>true</autoloop>\n"
                                               "        <autoloopdelay>1</autoloopdelay>\n",
                                               name="AMB"), "autoloop"),
    ("GPI Output on port 2", item("GPIOUTPUT", "Pulse", 16, "        <gpoport>2</gpoport>\n"), "actions"),
    ("OSC Output, a string", item("OSCOUTPUT", "Tell", 17,
                                  "        <output>Sink</output>\n        <path>/test/text</path>\n"
                                  "        <message>hello</message>\n        <osctype>String</osctype>\n"
                                  "        <usebundle>false</usebundle>\n"), "actions"),
    ("OSC Output, an integer in a bundle", item("OSCOUTPUT", "Count", 18,
                                                "        <output>Sink</output>\n        <path>/test/count</path>\n"
                                                "        <message>42</message>\n        <osctype>Integer</osctype>\n"
                                                "        <usebundle>true</usebundle>\n"), "actions"),
    ("HTTP GET", item("HTTPGET", "Get", 19, "        <url>http://127.0.0.1:@HTTP@/get?x=1</url>\n"), "actions"),
    ("HTTP POST with data", item("HTTPPOST", "Post", 20,
                                 "        <url>http://127.0.0.1:@HTTP@/post</url>\n"
                                 "        <httpdata>\n            <componentdata>\n"
                                 "                <key>event</key>\n                <value>played</value>\n"
                                 "            </componentdata>\n        </httpdata>\n"), "actions"),
    ("Shell Command", item("SHELLCOMMAND", "Shell", 21,
                           "        <commandline>sh -c \"echo ran &gt;&gt; @WORK@/shell.log\"</commandline>\n"
                           "        <waitforfinish>false</waitforfinish>\n"), "actions"),
]


LOOPER = next(i for i, (_, _, how) in enumerate(ROWS) if how == "autoloop")


def main():
    xml = ['<?xml version="1.0" encoding="UTF-8"?>', "<items>",
           "    <allowremotetriggering>true</allowremotetriggering>"]
    xml += [x for _, x, _ in ROWS]
    xml.append("</items>")
    with open(os.path.join(FIXTURES, "playout_window_more.xml"), "w", encoding="utf-8") as f:
        f.write("\n".join(xml) + "\n")

    out = ["# Generated by oracle/playout_window/make_more.py: do not edit.",
           "# The follow-up to playout_window.scenario: a preview channel, the server's",
           "# movie OSC, Auto Play and Auto-Loop, the side channels and a shadow server.",
           "# movie <channel> <layer> <file> <time> <total> <in> <length> <fps>: one frame",
           "# of the server's OSC for that layer.",
           "set gpi-inputs 12",
           "set settle 450",
           "set formats 1080i5000,720p5994",
           "set preview-channel 2",
           "set shadow on",
           "set shadow-address 127.0.0.2",
           "set shadow-formats 1080i5000",
           "set sinks on",
           "set allow-shell on",
           "set round 500",
           "",
           "# The Auto-Loop movie starts looping when the rundown opens; clearing",
           "# its channel stops it. That start is set-up, not the record.",
           "select %d" % LOOPER,
           "key F12",
           "wait 1500",
           "discard",
           ""]
    for row, (what, _, how) in enumerate(ROWS):
        out.append("select %d  # %s" % (row, what))
        if how == "actions":
            # Play Now from the GPI box (port 2): `key shift+F2` would also be
            # the preview modifier, which xdotool lets go of before the C++
            # client looks. Then with Shift really held: Shift+F2 is both
            # Play Now and Play's preview-modifier twin, Shift+F3 is Load on
            # the preview channel (the PVW redirect), and a Play after it
            # takes the row to program and clears its preview layer.
            out.extend("pulse 2" if a == "Play Now" else "key %s" % KEYS[a] for a in ORDER[:-1])
            out += ["keyheld shift F2", "keyheld shift F3", "key F2", "key %s" % KEYS[ORDER[-1]]]
        elif how == "autoplay":
            # The C++ hands over to the next Auto Play row two frames before the
            # end of the movie (time 1.96 of 2 at 25 fps), movie or still.
            # The Rust client takes a movie's OSC only when the clip has
            # not got further than the clock since its PLAY (issue 194), so
            # the clips here are 2 s long and the frames come late enough.
            out += ["key F2",
                    "wait 1000",
                    "movie 1 13 AMB.mov 1 2 0 2 25",
                    "wait 500",
                    "movie 1 13 AMB.mov 1.96 2 0 2 25",
                    "wait 1500",
                    "movie 1 22 GO1080P25.mov 1 2 0 2 25",
                    "wait 500",
                    "movie 1 22 GO1080P25.mov 1.96 2 0 2 25",
                    "wait 2500",
                    "key F1",
                    "key F12"]
        elif how == "autoloop":
            out += ["mark",
                    "key F2",
                    "wait 2500",
                    "unmark",
                    "key F1",
                    "wait 1500",
                    "key F12"]
        out.append("")
    with open(os.path.join(FIXTURES, "playout_window_more.scenario"), "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
