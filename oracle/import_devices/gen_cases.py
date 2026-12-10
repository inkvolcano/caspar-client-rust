"""Cases for oracle/import_devices: CasparCG.xml exports, whole and broken.

Prints one hex-encoded file per line (seeded, so the same every run).
"""
import random

R = random.Random(332)

GOOD = """<?xml version="1.0" encoding="UTF-8"?>
<servers>
  <server>
    <name>Main</name>
    <address>10.0.0.5</address>
    <port>5251</port>
    <username>u</username>
    <password>p</password>
    <description>Studio A</description>
    <shadow>Yes</shadow>
    <previewchannel>2</previewchannel>
    <lockedchannel>1</lockedchannel>
  </server>
  <!-- the backup -->
  <server>
    <name>Backup &amp; spare</name>
    <address>10.0.0.6</address>
    <port> 5250 </port>
  </server>
</servers>
"""

FIXED = [
    GOOD, "", "not xml", "<other/>", "<servers/>", "<servers></servers>", "<servers><server></servers>",
    "<servers><server><name>a</name></server>", "<servers name=\"A\" port=\"1\"><server/></servers>",
    "<servers><server><name>&#233;</name></server></servers>", "<servers><server><name>&bogus;</name></server></servers>",
    "<servers><server><port>x</port></server></servers>", "<servers><server><port>99999999999</port></server></servers>",
    "﻿<servers><server><name>bom</name></server></servers>", "<servers><server><name>a</name></server></servers>trailing",
    "<servers><server><name>a</name><name>b</name></server></servers>", "<servers><![CDATA[x]]></servers>",
    "<servers><server><name><![CDATA[<cd>]]></name></server></servers>", "<?xml version=\"1.0\"?>",
    "<servers><server attr='1' attr='2'/></servers>", "<servers>\r\n<server>\r\n<name>crlf</name>\r\n</server>\r\n</servers>",
    "<a><servers><server/></servers></a>", "<servers><server><name>a</name></server><servers/></servers>",
    "<servers><server><name>a</nam></server></servers>", "<servers><server><name>a<b>c</b>d</name></server></servers>",
    "<servers><!-- unclosed", "<servers>\r<server>\r<name>a\rb</name></server></servers>", "<servers><server><name>\"q\" 'a'</name></server></servers>", "<servers><server><name>a</name>",
]


def mutate(text):
    t = list(text)
    for _ in range(R.randint(1, 3)):
        if not t:
            break
        op = R.randrange(4)
        i = R.randrange(len(t))
        if op == 0:
            del t[i]
        elif op == 1:
            t.insert(i, R.choice("<>/&;\"'=!?[] \n-x"))
        elif op == 2:
            t = t[:i]
        else:
            t[i] = R.choice("<>/&;x ")
    return "".join(t)


def main():
    cases = list(FIXED)
    for _ in range(400):
        cases.append(mutate(R.choice([GOOD, FIXED[8], FIXED[6], FIXED[9]])))
    raw = [c.encode("utf-8") for c in cases]
    # Bytes that are not UTF-8: QTextStream reads each as U+FFFD.
    raw.append(b"<servers><server><name>a\xff\xe2\x82b</name></server></servers>")
    for c in raw:
        print(c.hex())


main()
