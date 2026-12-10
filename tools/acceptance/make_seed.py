#!/usr/bin/env python3
"""Writes last-night.seed.xml: the rundown the venue ran last night.

The acceptance run first lets the C++ client open and save it, so the file
the show day starts from is one the C++ client wrote itself. Rows (top level
and the expanded group's children, in the order the keyboard walks them):

    0  MOVIE  Open bumper  BUMPERS/OPEN 1-10, Auto Play (5 s clip)
    1  STILL  Logo         LOGO 1-30, MIX 12, Auto Play, a duration longer than the run
    2  GROUP  Segment      (expanded)
    3    MOVIE    Ambience     AMB 1-10, remote trigger id "amb"
    4    TEMPLATE Lower third  LOWER-THIRD 1-20, f0/f1 data, remote id "lt"
    5  MOVIE  Go           GO1080P25 2-10

Every item allows GPI, and the rundown allows remote triggering.
"""


def common(label, name, ch, layer, uid='', duration=0):
    return (f"<devicename>Venue</devicename><label>{label}</label><name>{name}</name><channel>{ch}</channel>"
            f"<videolayer>{layer}</videolayer><delay>0</delay><duration>{duration}</duration><allowgpi>true</allowgpi>"
            f"<allowremotetriggering>{'true' if uid else 'false'}</allowremotetriggering>"
            f"<remotetriggerid>{uid}</remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>")


def movie(label, name, ch, layer, uid='', autoplay=False):
    return ("<item><type>MOVIE</type>" + common(label, name, ch, layer, uid) +
            "<transition>CUT</transition><transitionDuration>0</transitionDuration><tween>Linear</tween>"
            "<direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop>"
            "<freezeonload>false</freezeonload><triggeronnext>false</triggeronnext>"
            f"<autoplay>{'true' if autoplay else 'false'}</autoplay><autoloop>false</autoloop>"
            "<autoloopdelay>5</autoloopdelay><color>Transparent</color><timecode></timecode></item>")


def still(label, name, ch, layer, autoplay=False, duration=0):
    return ("<item><type>STILL</type>" + common(label, name, ch, layer, duration=duration) +
            "<transition>MIX</transition><transitionDuration>12</transitionDuration><tween>Linear</tween>"
            "<direction>RIGHT</direction><useauto>false</useauto><triggeronnext>false</triggeronnext>"
            f"<autoplay>{'true' if autoplay else 'false'}</autoplay><autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>"
            "<color>Transparent</color></item>")


TEMPLATE = ("<item><type>TEMPLATE</type>" + common("Lower third", "LOWER-THIRD", 1, 20, "lt") +
            "<flashlayer>1</flashlayer><invokes><invoke>next</invoke></invokes><invokehotkeyindex>0</invokehotkeyindex>"
            "<invokelabels><invokelabel></invokelabel></invokelabels><usestoreddata>false</usestoreddata>"
            "<useuppercasedata>false</useuppercasedata><triggeronnext>false</triggeronnext><autoplay>false</autoplay>"
            "<sendasjson>false</sendasjson><newlinebehavior>2</newlinebehavior><autoloop>false</autoloop>"
            "<autoloopdelay>5</autoloopdelay><templatedata><componentdata><id>f0</id><value>Jane Doe</value>"
            "</componentdata><componentdata><id>f1</id><value>Presenter</value></componentdata></templatedata>"
            "<color>Transparent</color></item>")

GROUP = ("<item><type>GROUP</type><label>Segment</label><expanded>true</expanded><channel>1</channel>"
         "<videolayer>10</videolayer><delay>0</delay><duration>0</duration><allowgpi>true</allowgpi>"
         "<allowremotetriggering>false</allowremotetriggering><remotetriggerid></remotetriggerid><storyid></storyid>"
         "<triggerbank>0</triggerbank><notes>Interview</notes><autoplay>false</autoplay><loop>false</loop>"
         "<autoloop>false</autoloop><autoloopdelay>5</autoloopdelay><color>Transparent</color><items>"
         + movie("Ambience", "AMB", 1, 10, "amb") + TEMPLATE + "</items></item>")

DOC = ('<?xml version="1.0" encoding="UTF-8"?>\n<items><allowremotetriggering>true</allowremotetriggering>'
       + movie("Open bumper", "BUMPERS/OPEN", 1, 10, autoplay=True) + still("Logo", "LOGO", 1, 30, autoplay=True, duration=3600000)
       + GROUP + movie("Go", "GO1080P25", 2, 10) + "</items>\n")

if __name__ == '__main__':
    import os
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'last-night.seed.xml'), 'w', encoding='utf-8') as f:
        f.write(DOC)
