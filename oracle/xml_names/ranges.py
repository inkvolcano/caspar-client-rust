"""Turns xml_names' per-character answers into inclusive hex ranges."""
import sys

rows = [line.split() for line in open(sys.argv[1]) if len(line.split()[0]) == 4]


def ranges(column):
    out, start, prev = [], None, None
    for row in rows:
        c, yes = int(row[0], 16), row[column] == "1"
        if yes and start is not None and c == prev + 1:
            prev = c
            continue
        if start is not None:
            out.append((start, prev))
            start = None
        if yes:
            start = prev = c
    if start is not None:
        out.append((start, prev))
    return " ".join("%04x-%04x" % r for r in out)


with open(sys.argv[2], "w") as out:
    out.write("# QXmlStreamReader (Qt 6.4.2): which UTF-16 units from U+0080 (surrogates,\n"
              "# U+FFFE/F left out) it takes first / later in a name part. Made by\n"
              "# oracle/xml_names/build.sh. Ranges, hex, inclusive.\n")
    out.write("first " + ranges(1) + "\n")
    out.write("later " + ranges(2) + "\n")
