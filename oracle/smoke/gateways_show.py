#!/usr/bin/env python3
"""Writes crates/caspar-e2e/tests/fixtures/gateways.xml, the rundown of the
gateway and group show (work item 221). The rows are written the way the
C++ client writes them.

    python3 oracle/smoke/gateways_show.py crates/caspar-e2e/tests/fixtures/gateways.xml
"""
def common(channel, layer, delay=0, duration=0):
    return (f"<channel>{channel}</channel><videolayer>{layer}</videolayer><delay>{delay}</delay>"
            f"<duration>{duration}</duration><allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>"
            "<remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>")

def still(label, layer, duration=0, autoplay=False):
    return (f"<item><type>STILL</type><devicename>Server</devicename><label>{label}</label><name>CG1080I50</name>"
            + common(1, layer, 0, duration) +
            "<transition>CUT</transition><transitionDuration>0</transitionDuration><tween>Linear</tween>"
            "<direction>RIGHT</direction><useauto>false</useauto><triggeronnext>false</triggeronnext>"
            f"<autoplay>{'true' if autoplay else 'false'}</autoplay><autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>"
            "<color>Transparent</color></item>")

def movie(label, layer, duration=0, autoplay=False):
    return (f"<item><type>MOVIE</type><devicename>Server</devicename><label>{label}</label><name>AMB</name>"
            + common(1, layer, 0, duration) +
            "<transition>MIX</transition><transitionDuration>10</transitionDuration><tween>Linear</tween>"
            "<direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop><freezeonload>false</freezeonload>"
            f"<triggeronnext>false</triggeronnext><autoplay>{'true' if autoplay else 'false'}</autoplay><autoloop>false</autoloop>"
            "<autoloopdelay>5</autoloopdelay><color>Transparent</color><timecode>00:00:10:18</timecode></item>")

def template(label, layer):
    return (f"<item><type>TEMPLATE</type><devicename>Server</devicename><label>{label}</label><name>CASPAR_TEXT</name>"
            + common(1, layer) +
            "<flashlayer>1</flashlayer><invokes><invoke>leftTab</invoke></invokes><invokehotkeyindex>0</invokehotkeyindex>"
            "<invokelabels><invokelabel></invokelabel></invokelabels><usestoreddata>false</usestoreddata>"
            "<useuppercasedata>false</useuppercasedata><triggeronnext>false</triggeronnext><autoplay>false</autoplay>"
            "<sendasjson>false</sendasjson><newlinebehavior>2</newlinebehavior><templatedata><componentdata><id>f0</id>"
            "<value>Guest</value></componentdata></templatedata><color>Transparent</color></item>")

def gateway(kind, gid, exit=None, layer=10):
    label = f"{gid} {exit}" if exit else f"{gid} entrance"
    return (f"<item><type>{kind}</type><label>{label}</label>" + common(1, layer) +
            f"<gatewayid>{gid}</gatewayid><isexit>{'true' if exit else 'false'}</isexit><exitlabel>{exit or ''}</exitlabel>"
            "<selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>false</conditionenabled>"
            "<conditionoperator>0</conditionoperator><conditionhour>0</conditionhour><conditionminute>0</conditionminute>"
            "<conditionsecond>0</conditionsecond><conditionexitlabel></conditionexitlabel><color>Transparent</color></item>")

def group(label, rows, autoplay=False, autoloop=False, delay=5, duration=0):
    return (f"<item><type>GROUP</type><label>{label}</label><expanded>false</expanded>" + common(1, 10, 0, duration) +
            f"<notes></notes><autoplay>{'true' if autoplay else 'false'}</autoplay><loop>false</loop>"
            f"<autoloop>{'true' if autoloop else 'false'}</autoloop><autoloopdelay>{delay}</autoloopdelay>"
            "<color>Transparent</color><items>" + "".join(rows) + "</items></item>")

rows = [
    still("Opener", 10, 50, True),                       # 0
    gateway("AUTOPLAYGATEWAY", "g1"),                    # 1
    still("Skipped", 11),                                # 2
    gateway("AUTOPLAYGATEWAY", "g1", "Exit A"),          # 3
    movie("After", 12),                                  # 4
    gateway("COMMANDGATEWAY", "c1"),                     # 5
    still("Not this", 13),                               # 6
    gateway("COMMANDGATEWAY", "c1", "Exit A"),           # 7
    movie("Commanded", 14),                              # 8
    gateway("FOCUSGATEWAY", "f1"),                       # 9
    still("Between", 15),                                # 10
    gateway("FOCUSGATEWAY", "f1", "Exit A"),             # 11
    still("Landed", 16),                                 # 12
    group("Chain", [still("First", 20, 50, True), gateway("AUTOPLAYGATEWAY", "g2", None, 10),
                    still("Jumped", 21), gateway("AUTOPLAYGATEWAY", "g2", "Exit A", 10), movie("Last", 22)],
          autoplay=True),                                # 13
    group("Plain", [still("Bug", 30), template("Name", 31), movie("Clip", 32)]),   # 14
]
import sys
xml = '<?xml version="1.0" encoding="UTF-8"?>\n<items>\n<allowremotetriggering>false</allowremotetriggering>\n' + "\n".join(rows) + "\n</items>\n"
open(sys.argv[1], "w").write(xml)
