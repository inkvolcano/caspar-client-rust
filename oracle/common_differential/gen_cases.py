#!/usr/bin/env python3
"""Writes the random (seeded) cases for the caspar-common differential check
(item 168).

Two files, beside this script:

  rules_cases.txt  batch A rules (RundownTiming, RundownVersions,
                   TimeTriggerRules, AsRunLog, AutoSaveNaming, UndoSnapshot,
                   InspectorUndoRules, FindReplaceRules, DropRules,
                   FrozenRules, StandingFailures, ShotboxRules), one case a
                   line in oracle/common_rules/cases.txt's format. The
                   existing rules_oracle answers them.
  cases.jsonl      batch B and C rules, one JSON object a line, keyed by "k".
                   Batch C kinds use the same fields as the records
                   oracle/common_batch_c writes (so the port side is the one
                   oracle_batch_c.rs already checks); batch B kinds are new
                   and documented in differential.cpp.

Run sheet, live run sheet and check-in rules are item 176's
(oracle/sheets/gen_cases.py) and readiness is item 175's, so they are not
repeated here. Times are local with TZ=UTC; daylight saving is item 172's.

  python3 oracle/common_differential/gen_cases.py
"""
import json
import os
import random
import struct

SEED = 168
R = random.Random(SEED)
HERE = os.path.dirname(os.path.abspath(__file__))

# Characters that tripped ports before: Qt's per-code-unit case folding and
# letter tests, full case mapping, UTF-16 vs UTF-8 order, Unicode spaces and
# digits, controls, and the AMCP/CSV/XML/path/JSON specials.
ASCII = "abcxyzABCXYZ0129_ "
PUNCT = ".,-/\\\"'&<>%:;()+*?[]{}|=$#@!~`^"
UNICODE = [
    "é", "É", "ß", "ẞ", "İ", "ı", "ſ", "K", "Σ", "σ", "ς", "ﬃ", "Å", "ä", "ǅ",
    "й", "中", "ア", "٣", "١", "²", "½", "\u00a0", "\u2003", "\u3000", "\u2028",
    "\u200b", "\ufeff", "\ue000", "\uffff", "😀", "🎬", "𝔸", "\u0301", "\t", "\n",
    "\r", "\x01", "\x1f", "\x7f", "\x85",
]


def ch():
    roll = R.random()
    if roll < 0.55:
        return R.choice(ASCII)
    if roll < 0.8:
        return R.choice(PUNCT)
    return R.choice(UNICODE)


def fbits(v):
    """A double as its IEEE bits in hex, which both sides read exactly."""
    return "%x" % struct.unpack("<Q", struct.pack("<d", float(v)))[0]


def text(lo=0, hi=12):
    return "".join(ch() for _ in range(R.randint(lo, hi)))


def word(lo=1, hi=8):
    return "".join(R.choice("abcdefghijklmnopqrstuvwxyzABCXYZ0123456789_-")
                   for _ in range(R.randint(lo, hi)))


def esc(field):
    out = []
    for c in field:
        if c == "\\":
            out.append("\\\\")
        elif c == "\t":
            out.append("\\t")
        elif c == "\n":
            out.append("\\n")
        elif c == "\r":
            out.append("\\r")
        elif ord(c) < 0x20 or ord(c) == 0x7f:
            out.append("\\u{%X}" % ord(c))
        else:
            out.append(c)
    return "".join(out)


def dt():
    return "%04d-%02d-%02d %02d:%02d:%02d.%03d" % (
        R.choice([1999, 2025, 2026, 2027, 2038]), R.randint(1, 12), R.randint(1, 28),
        R.randint(0, 23), R.randint(0, 59), R.randint(0, 59), R.choice([0, 0, 1, 500, 999, R.randint(0, 999)]))


def date():
    return "%04d-%02d-%02d" % (R.choice([2024, 2025, 2026]), R.randint(1, 12), R.randint(1, 28))


def hms():
    return "%02d:%02d:%02d" % (R.randint(0, 23), R.randint(0, 59), R.randint(0, 59))


def num_text():
    """A double as the harness's toDouble and Rust's parse both read it."""
    roll = R.random()
    if roll < 0.3:
        return str(R.randint(-100, 100000))
    if roll < 0.6:
        return repr(round(R.uniform(-50, 7200), R.randint(0, 6)))
    if roll < 0.75:
        return repr(R.choice([0.5, 1.5, 2.5, 59.5, 3599.5, 0.0005, 0.49999999999, 86399.5, -0.5, -0.0, 1e9, 1e-9]))
    if roll < 0.8:
        return R.choice(["inf", "-inf", "nan"])
    return repr(R.uniform(0, 100000))


def clock_text():
    """Hard-out and trigger text: mostly clocks, some damaged."""
    parts = [str(R.randint(0, 30)) for _ in range(R.randint(1, 4))]
    if R.random() < 0.5:
        parts = [p.zfill(2) for p in parts]
    sep = R.choice([":", ":", ":", ".", " ", ": ", "h"])
    s = sep.join(parts)
    roll = R.random()
    if roll < 0.15:
        s = " " + s + " "
    elif roll < 0.25:
        s = s.replace("1", "١")
    elif roll < 0.35:
        s += R.choice([" PM", "am", "x", ":", "-", "+1"])
    elif roll < 0.42:
        s = R.choice(["", " ", "now", "-1:00", "+1:00", "24:00", "23:59:60", "00:00:00", "12:5", "1:2:3:4"])
    elif roll < 0.48:
        s = text(0, 6)
    return s


def path_text():
    folder = R.choice(["D:/Shows/", "C:\\x\\", "/home/u/", "", "../", "\\\\srv\\share\\", "a//b/", "./", "C:"])
    stem = R.choice([word(), "Late Show", text(1, 10), "a.b.c", ".hidden", "Show (1)", "x" * R.randint(40, 90)])
    ext = R.choice([".xml", ".XML", "", ".xml.bak", ".", ".txt", ".xml "])
    return folder + stem + ext


def version_names(path):
    base = path.replace("\\", "/").split("/")[-1]
    stem = base.rsplit(".", 1)[0] if "." in base else base
    names = []
    for _ in range(R.randint(0, 14)):
        roll = R.random()
        stamp = "%04d-%02d-%02d %02d%02d%02d" % (R.choice([2026, 2025]), R.randint(1, 13), R.randint(0, 31),
                                                 R.randint(0, 24), R.randint(0, 60), R.randint(0, 59))
        if roll < 0.6:
            names.append("%s %s.xml" % (stem, stamp))
        elif roll < 0.7:
            names.append("%s %s.XML" % (stem.upper(), stamp))
        elif roll < 0.8:
            names.append("%s  %s.xml" % (stem, stamp))
        elif roll < 0.9:
            names.append("%s %s (2).xml" % (stem, stamp))
        else:
            names.append(text(0, 20))
    return names


AMCP = ["PLAY", "LOADBG", "LOAD", "STOP", "CLEAR", "CG", "MIXER", "CALL", "PAUSE", "RESUME", "play", "Play", "INFO", "VERSION", "CINF", "THUMBNAIL"]


def amcp_line():
    verb = R.choice(AMCP)
    where = R.choice(["1", "1-10", "2-0", "1-", "-1", "x-y", "1-10-3", "999999999999-1", "1 -10", "", "01-010", "1-2147483648"])
    what = R.choice(['"AMB"', '"AMB, final"', "AMB", '"a \\"q\\" b"', '"open', "", '"é 😀"', "ADD 1 x 1", "MASTERVOLUME 0.5", text(0, 10)])
    rest = R.choice(["", " MIX 25 LINEAR RIGHT", " LOOP", "  ", "\t", " SEEK 10"])
    sep = R.choice([" ", " ", "  ", "\t"])
    line = verb + sep + where + sep + what + rest
    if R.random() < 0.15:
        line = "  " + line + "  "
    if R.random() < 0.05:
        line = text(0, 30)
    return line


def rundown_xml():
    items = []
    for _ in range(R.randint(0, 4)):
        roll = R.random()
        if roll < 0.4:
            items.append("<item><type>MOVIE</type><label>%s</label></item>" % xml_text())
        elif roll < 0.6:
            items.append("<item><thumbnail>%s</thumbnail><referenceimage>data:image/png;base64,%s</referenceimage></item>"
                         % (R.choice(["iVBORw0KGgo=", "", "AAAA" * R.randint(1, 50)]), "QUJD" * R.randint(0, 30)))
        elif roll < 0.7:
            items.append("<item><notes>%s</notes></item>" % xml_text())
        else:
            items.append("<item/>")
    return R.choice(["<items>%s</items>", "<?xml version=\"1.0\"?>\n<items>%s</items>\n", "%s", "<items>%s"]) % "".join(items)


def xml_text():
    return text(0, 10).replace("&", "&amp;").replace("<", "&lt;")


def rules_cases():
    out = []

    def add(name, *args):
        out.append("\t".join([name] + [esc(str(a)) for a in args]))

    for _ in range(200):
        add("timing.parseHardOut", clock_text())
        add("timing.formatTimeOfDay", R.choice([R.randint(-1000, 90000), R.randint(-100000, 300000), 86399, 86400, 0, -1]))
        add("timing.formatLength", num_text())
        add("timing.overBy", R.randint(0, 86400), num_text(), R.randint(0, 86400))
        add("timing.clipSeconds", num_text(), R.randint(-10, 2000), R.randint(-10, 2000), R.choice(["25", "50", "29.97", "0", "59.94", "-1", "23.976"]))
        add("timing.durationSeconds", R.randint(-100, 100000), R.choice(["true", "false"]), R.choice(["0", "25", "50", "29.97", "-5", "0.5"]))
        add("timing.hardOutIn", R.choice([
            "<items><hardout>%s</hardout></items>" % clock_text(),
            "<items><allowremotetriggering>false</allowremotetriggering><hardout>%s</hardout><item/></items>" % clock_text(),
            "<items><item><hardout>%s</hardout></item></items>" % clock_text(),
            "<items><hardout/></items>", "", "<hardout>%s</hardout>" % clock_text(), text(0, 20),
            "<items><hardout>%s</hardout><hardout>%s</hardout></items>" % (clock_text(), clock_text()),
            "<items>\n  <hardout> %s </hardout>\n</items>" % clock_text(),
        ]))

    for _ in range(150):
        p = path_text()
        add("versions.folderFor", p)
        add("versions.versionName", p, dt())
        names = version_names(p)
        for n in names[:2]:
            add("versions.versionTime", p, n)
        add("versions.versionsAmong", p, *names)
        add("versions.beyondKept", p, R.randint(0, 12), *names)

    for _ in range(250):
        t = clock_text()
        add("triggers.parse", t)
        add("triggers.normalised", t)
        add("triggers.next", R.choice([hms(), hms(), "invalid"]), dt())
        add("triggers.due", R.choice([hms(), "invalid"]), R.choice([dt(), "invalid"]), dt())
        when = hms()
        now = dt()
        add("triggers.countdown", when, now)
        # Near the trigger, where off-by-one-second answers hide.
        add("triggers.due", when, now[:11] + when + ".000", now[:11] + when + R.choice([".000", ".999", ".001"]))

    for _ in range(300):
        line = amcp_line()
        add("asrun.words", line)
        add("asrun.fromCommand", line)
        add("asrun.csvField", text(0, 14))
        add("asrun.csvLine", dt(), R.choice(["Main", "Ser,ver", 'a "b"', text(0, 8)]), line)
    for _ in range(100):
        add("asrun.fileName", date())
        add("asrun.dateOf", R.choice(["AsRun_%s.csv" % date(), "AsRun_%04d-%02d-%02d.csv" % (R.randint(0, 9999), R.randint(0, 13), R.randint(0, 32)),
                                      "asrun_%s.CSV" % date(), "AsRun_%s.csv.bak" % date(), "AsRun_%s" % date(), text(0, 20), "AsRun_%s.csv" % date().replace("-", "")]))
        names = ["AsRun_%s.csv" % date() for _ in range(R.randint(0, 8))] + [text(0, 12) for _ in range(R.randint(0, 2))]
        add("asrun.expired", date(), R.randint(-1, 400), *names)

    for _ in range(300):
        p = path_text()
        add("autosave.stemFor", p)
        add("autosave.markerLineFor", p)
    for _ in range(200):
        # Latin-1 lines: any byte.
        raw = "".join(chr(R.randint(0x20, 0xff)) if R.random() < 0.3 else R.choice("%2FAZaz09 -") for _ in range(R.randint(0, 30)))
        add("autosave.originalPathFromLine", R.choice([
            "<!-- casparcg-client autosave of: %s -->" % raw, "<!-- casparcg-client autosave of:%s-->" % raw,
            "<!-- casparcg-client autosave of: %s" % raw, raw, "  <!-- casparcg-client autosave of: %s -->  " % raw,
            "<!-- CASPARCG-CLIENT autosave of: %s -->" % raw]))

    for _ in range(120):
        x = rundown_xml()
        add("undo.pack", x)
        add("undo.withoutPictures", x)
        add("undo.roundTrip", x)
    for _ in range(200):
        add("inspector.keyCanEdit", "0x%x" % R.choice([R.randint(0, 0x7f), R.randint(0x1000000, 0x1000060), R.randint(0x20, 0x10ffff), 0x01000000 + R.randint(0, 0xff)]))

    for _ in range(400):
        haystack = text(0, 40)
        needle = R.choice([text(1, 3), haystack[R.randint(0, max(0, len(haystack) - 1)):][:R.randint(1, 4)] or "a", R.choice(UNICODE), "ss", "SS", "ß"])
        mc, ww = R.choice(["true", "false"]), R.choice(["true", "false"])
        add("find.matches", haystack, needle, mc, ww)
        add("find.replaced", haystack, needle, R.choice(["", "X", "$1", "\\1", "<$0>", text(0, 4)]), mc, ww)
        add("find.excerpt", haystack, needle, mc, ww, R.choice([0, 1, 5, 10, 20, 80]))

    for _ in range(300):
        top = R.randint(-50, 500)
        height = R.randint(0, 80)
        add("drop.placeFor", R.choice(["true", "false"]), R.randint(top - 10, top + height + 10), top, height,
            R.choice(["true", "false"]), R.choice(["true", "false"]))
        now = R.randint(0, 10 ** 7)
        add("frozen.isFrozen", now, now - R.randint(-5000, 20000), R.choice(["0", "12", "12.5", "-1", "1e9"]), R.choice(["0", "60", "59.94", "-3"]),
            R.choice(["true", "false"]), R.choice(["true", "false"]), R.choice([0, 3000, 500, -1]))
        add("standing.commandOf", R.choice([amcp_line(), "Failed: " + amcp_line(), text(0, 30), amcp_line() + "\r\n" + amcp_line()]))
        add("shotbox.accepts", R.choice(["MOVIE", "STILL", "GROUP", "TEMPLATE", "movie", "", "AUDIO", "SEPARATOR", "CUSTOMCOMMAND", word()]))
        add("shotbox.room", R.randint(-5, 200))
        add("shotbox.moveTarget", R.randint(-3, 60), R.randint(-3, 60), R.randint(-1, 60))
        add("shotbox.dropNotice", R.randint(-2, 40), R.randint(-2, 40), R.randint(-2, 40))
    return out


# ---- batch B and C

def json_value(depth=0):
    roll = R.random()
    if depth > 3 or roll < 0.45:
        return R.choice([
            lambda: R.randint(-10 ** R.randint(1, 20), 10 ** R.randint(1, 20)),
            lambda: R.uniform(-1e6, 1e6),
            lambda: R.choice([0.1, 1e21, 1e-7, 5e-324, 1.5, 2.5, 9007199254740993, -0.0, 1e300, 123456.789]),
            lambda: text(0, 8),
            lambda: R.choice([True, False, None]),
        ])()
    if roll < 0.75:
        return [json_value(depth + 1) for _ in range(R.randint(0, 4))]
    return {text(0, 5): json_value(depth + 1) for _ in range(R.randint(0, 4))}


def json_doc():
    doc = json_value()
    if not isinstance(doc, (list, dict)) and R.random() < 0.7:
        doc = [doc]
    s = json.dumps(doc, ensure_ascii=R.random() < 0.5)
    roll = R.random()
    if roll < 0.25:
        i = R.randint(0, len(s))
        s = s[:i] + R.choice([",", "}", "]", "\"", "\\", "x", " ", "\\q", "nul", "01", "1e400", "\x01", "-", ":"]) + s[i:]
    elif roll < 0.35:
        s = s[:R.randint(0, len(s))]
    elif roll < 0.4:
        s = s + R.choice([" ", " x", "\n", "{}"])
    return s


def media_info():
    stream_v = {"codec": {"long_name": R.choice(["H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10", "Apple ProRes (iCodec Pro)", "VP8", "Some codec (x) image", "DV (Digital Video)", text(0, 10)]),
                          "type": "video"},
                "width": R.choice([1920, 720, 1, 0, "640", -4]), "height": R.choice([1080, 576, 0, "360"]),
                "pix_fmt": R.choice(["yuv420p", "yuva444p10le", "ya8", "rgba", "gbrap", "", "pal8"]),
                "duration": R.choice(["10.000000", "3", "0", "-1", "x", "86400.5"]),
                "nb_frames": R.choice(["250", "75", "1", "0", "x", "1001"])}
    stream_a = {"codec": {R.choice(["long_name", "name"]): R.choice(["AAC (Advanced Audio Coding)", "opus", "PCM signed 16-bit little-endian", text(0, 8)]), "type": "audio"},
                "channels": R.choice([1, 2, 6, 8, 16, 0]), "sample_rate": R.choice(["48000", "44100", "8000", "x", "0"])}
    streams = []
    if R.random() < 0.85:
        streams.append(stream_v)
    if R.random() < 0.7:
        streams.append(stream_a)
    R.shuffle(streams)
    doc = {"streams": streams, "format": {"duration": R.choice(["155.2", "3599.5", "0.4", "7322.49", "x", "-3", "86399.4"])}}
    if R.random() < 0.7:
        doc["field_order"] = R.choice(["progressive", "bff", "tt", "unknown"])
    for s in streams:
        if R.random() < 0.15:
            for key in list(s):
                if R.random() < 0.3:
                    del s[key]
    return json.dumps(doc)


def xml_element(depth=0):
    name = R.choice(["configuration", "paths", "media-path", "channels", "channel", "video-mode", "consumers", "screen",
                     "decklink", "device", "ndi", "name", "controllers", "tcp", "port", "osc", "a", "b"])
    attrs = ""
    for _ in range(R.choice([0, 0, 0, 1, 2])):
        attrs += ' %s="%s"' % (R.choice(["id", "disable", "x"]), R.choice(["1", "true", word(), "a &amp; b", "&lt;"]))
    if depth > 3 or R.random() < 0.3:
        body = R.choice([word(), "", " %s " % word(), "a &amp; b", "&#x41;&#66;", "<![CDATA[ x ]]>", "&lt;tag&gt;",
                         "<!-- c -->", "é 😀", "1\n2"])
        if R.random() < 0.15:
            return "<%s%s/>" % (name, attrs)
    else:
        body = R.choice(["", "\n", "\n    ", "\r\n  "]).join(xml_element(depth + 1) for _ in range(R.randint(0, 4)))
    return "<%s%s>%s</%s>" % (name, attrs, body, name)


def xml_doc():
    s = xml_element()
    s = R.choice(["", "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n", "\ufeff", "<!-- top -->\n"]) + s + R.choice(["", "\n", "\n<!-- after -->\n", " junk"])
    roll = R.random()
    if roll < 0.3:
        i = R.randint(0, len(s))
        s = s[:i] + s[i + 1:]
    elif roll < 0.4:
        s = s[:R.randint(0, len(s))]
    elif roll < 0.5:
        i = R.randint(0, len(s))
        s = s[:i] + R.choice(["<", ">", "&", "\"", "</x>", "<!--", "]]>", "&foo;", "\x01"]) + s[i:]
    elif roll < 0.75:
        # Constructs a hand-written reader gets wrong (item 168 found them):
        # control characters, names Qt scans to the next delimiter, `<!`
        # forms, repeated attributes, character references.
        i = R.randint(0, len(s))
        s = s[:i] + R.choice([
            "\x01", "\x1f", "\ufffe", "\uffff", "\x00", "{", "<-", "<0", "<{a/>", "<!x", "<!", "<![C", "<!D", "</>",
            "</-a>", "<![CDAA[", "<!DOCTYPE x>", "&#6;", "&#x1F;", "&#xFFFE;", "&#9;", "&#x10FFFF;", " x=\"1\" x=\"2\"",
            " b{c=\"1\"", "<a\x01b/>", "<?pi \x01?>", "<!-- \x01 -->", "<![CDATA[\x01]]>", "\u0085", "?>", "<?x?>",
        ]) + s[i:]
    return s


def log_text():
    lines = []
    for _ in range(R.randint(0, 6)):
        roll = R.random()
        stamp = "%04d-%02d-%02d %02d:%02d:%02d.%03d" % (2026, R.randint(1, 12), R.randint(1, 28), R.randint(0, 23), R.randint(0, 59), R.randint(0, 59), R.randint(0, 999))
        if roll < 0.6:
            lines.append("[%s] [%d] [%s] %s" % (stamp, R.randint(1, 99999), R.choice("DIWCFX"), text(0, 20).replace("\n", " ").replace("\r", " ")))
        elif roll < 0.75:
            lines.append("  " + text(0, 15).replace("\n", " "))
        elif roll < 0.85:
            lines.append("[%s]%s[%s]%s[%s] x" % (stamp, R.choice(["", " ", "  ", "\t"]), R.randint(0, 9), R.choice([" ", ""]), R.choice("DIW")))
        else:
            lines.append(text(0, 20))
    return R.choice(["\n", "\r\n"]).join(lines) + R.choice(["", "\n", "\r\n"])


SCHEMA_KINDS = ["general", "paths", "scanner", "osc", "html", "ndi", "ffmpeg", "audio", "flash", "channel", "screen",
                "decklink", "port", "ndi-output", "system-audio", "ffmpeg-output", "artnet", "fixture", "bluefish",
                "producer", "tcp", "predefined-client", "custom-mode", "template-host"]


def value_text():
    return R.choice([
        str(R.randint(-100, 70000)), repr(R.uniform(-10, 10)), "%d.%d.%d.%d" % tuple(R.randint(0, 300) for _ in range(4)),
        "%dms" % R.randint(0, 999), "%d frames" % R.randint(0, 9), "%ss" % R.choice(["1", "1.5", "x"]), word(),
        R.choice(["true", "false", "TRUE", "yes", "", " ", "PAL", "1080i5000", "my1080", "bt709", "Fill", "uniform", "0x10",
                  "١٢", "1e3", "+4", "-0", "65535", "65536", "localhost", "host.local", "a b", "nan", "inf"]),
        text(0, 6)])


def batch_cases():
    cases = []

    def put(**record):
        cases.append(record)

    # ---- batch B (new kinds, see differential.cpp)
    for _ in range(600):
        put(k="json", **{"in": json_doc()})
    for _ in range(300):
        vals = [R.choice([R.uniform(-5, 60), R.randint(-3, 40), 0.0, R.uniform(0, 1e4), 1e9, -1.0]) for _ in range(4)]
        put(k="clip", **{"in": [fbits(v) for v in vals]})
    for _ in range(300):
        put(k="ndi-command", action=R.choice(["PLAY", "LOADBG", "LOAD", "play"]), channel=R.randint(-1, 9), layer=R.randint(-1, 999),
            source=R.choice([text(0, 20), "STUDIO-PC (Camera 1)", " A%1 (B%2) \\ \"q\" ", ""]),
            transition=R.choice(["MIX", "WIPE", "CUT", "PUSH", "SLIDE", "", "mix"]), duration=R.randint(-1, 100),
            tween=R.choice(["Linear", "easeInSine", "", "linear"]), direction=R.choice(["RIGHT", "LEFT", ""]), low=R.random() < 0.5)
        reply_lines = [R.choice(["200 NDI LIST OK", "201 NDI LIST OK", "404 NDI LIST FAILED", "200 OK"])]
        for _ in range(R.randint(0, 6)):
            reply_lines.append("%s%s \"%s\" %s" % (R.choice(["", " ", "  ", "+", "x"]), R.choice([str(R.randint(0, 20)), "02", "١"]),
                                                    text(0, 12).replace("\r", "").replace("\n", ""), word()))
        reply = R.choice(["\r\n", "\n"]).join(reply_lines) + R.choice(["\r\n\r\n", "\r\n", "\n\n", "", "\n"])
        put(k="ndi-list", **{"in": reply})
        put(k="ndi-complete", **{"in": R.choice([reply, reply[:R.randint(0, len(reply))], "400", "200 OK\r\n", "404 X\n"])})
    for _ in range(300):
        put(k="presenter-host", **{"in": R.choice(["192.168.1.%d" % R.randint(0, 300), "::FFFF:10.0.0.%d" % R.randint(0, 9), "::ffff:abcd",
                                                     " fe80::1%eth0 ", "0.0.0.0", "::", "%x", "host.local", "::1", "[::1]",
                                                     "2001:db8::%x" % R.randint(0, 65535), " ", "", text(0, 10)])})
        put(k="presenter-url", host=R.choice(["10.0.0.4", "::1", "fe80::1%eth0", "h", ""]), port=R.randint(-1, 70000), token=text(0, 12))
        put(k="presenter-play", channel=R.randint(-1, 9), layer=R.randint(-1, 2000), url=R.choice(["http://x/%1?a=%2", text(0, 20), "http://h/p a\"b"]))
        put(k="presenter-clear", channel=R.randint(-1, 9), layer=R.randint(-1, 2000))
    for _ in range(300):
        put(k="image-file", **{"in": R.choice([word() + R.choice([".png", ".PNG", ".jpg", ".jpeg", ".gif", ".GiF", ".bmp", ".tga", ".webp", ".tif", ".tiff", ".png/", ""]),
                                               text(0, 10)])})
        put(k="image-hover", w=R.randint(-5, 5000), h=R.randint(-5, 5000))
        put(k="image-note", note=text(0, 20))
        put(k="image-hint", note=text(0, 10), hint=text(0, 10))
    for _ in range(400):
        put(k="mediainfo", **{"in": media_info() if R.random() < 0.9 else json_doc()})
        put(k="mediainfo-rate", **{"in": fbits(R.choice([R.uniform(0, 120), round(R.uniform(0, 120), 2), 23.976, 29.97, 59.94, 7.005, 0.0]))})
        put(k="mediainfo-length", **{"in": fbits(R.choice([R.uniform(-10, 200000), round(R.uniform(0, 7200), 1), R.randint(0, 90000) + 0.5, 0.0]))})
    for _ in range(300):
        rel = R.choice(["", "x/", "a\\b\\", "\\\\a\\", "/lead/"]) + R.choice([word(), " ", "", text(0, 6)]) + R.choice([".ograf.json", ".OGRAF.json", ".ograf", ".json", ""])
        put(k="ograf-library", name=R.choice(["", " ", word(), text(0, 10)]), path=rel)
    for _ in range(200):
        fields = [[R.choice(["f0", "f1", word(), text(1, 4)]), text(0, 14)] for _ in range(R.randint(0, 5))]
        put(k="preview-data", fields=fields, json=R.random() < 0.5, upper=R.random() < 0.5, nl=R.randint(0, 2))
        put(k="preview-js", **{"in": text(0, 20)})
        obj = json_doc() if R.random() < 0.5 else json_doc().replace("\"", "'")
        put(k="preview-debug", **{"in": obj})
        put(k="preview-fit", pw=R.randint(-1, 3000), ph=R.randint(-1, 3000), dw=R.choice([1920, 1280, 0, R.randint(1, 4000)]), dh=R.choice([1080, 720, 0, R.randint(1, 4000)]))
    for _ in range(200):
        put(k="scan-notice", **{"in": R.choice([0, R.randint(0, 10 ** 12), 64 * 1024 * 1024, 64 * 1024 * 1024 + 1, -1, 1023, 1024, 1048576])})
        payload = "".join(R.choice(["base64,", "AAA=", "+/", "QQ", "!", " ", "a", "\"", "'", ")", "\n", "B64,", "base64;", "é"]) for _ in range(R.randint(0, 12)))
        put(k="scan-strip", **{"in": payload})
    for _ in range(200):
        sources = [R.choice(["%s (%s)" % (word(), R.choice(["Out 1", "out 1", "CasparCG", "CasparCG 2", "x (CasparCG 3)", "CasparCG  4", word()])),
                             word() + " CasparCG", text(0, 10)]) for _ in range(R.randint(0, 6))]
        put(k="capture-find", sources=sources, name=R.choice(["", " OUT 1 ", "Out 1", word(), "casparcg"]))
        put(k="capture-still", channel=R.randint(-1, 9), stamp=R.choice([1765340000123, R.randint(0, 4 * 10 ** 12), 0]))

    # ---- batch C (the record shapes oracle/common_batch_c writes)
    for _ in range(400):
        put(k="sanitise", **{"in": text(0, 80)})
        put(k="release", **{"in": R.choice([
            "v%d.%d.%d" % (R.randint(0, 99), R.randint(0, 99), R.randint(0, 99)),
            "v%d.%d.%d-%d" % (R.randint(0, 9), R.randint(0, 9), R.randint(0, 9), R.randint(0, 999)),
            "v%d.%d.%d-build%d" % (R.randint(0, 9), R.randint(0, 9), R.randint(0, 9), R.randint(0, 999)),
            "build-%d" % R.randint(0, 9999), "BUILD %d" % R.randint(0, 999), "%d.%d build %d" % (R.randint(0, 9), R.randint(0, 9), R.randint(0, 999)),
            "v%d" % R.randint(0, 10 ** 12), text(0, 12), "v%s.%s" % (R.choice(["٢", "2", "²"]), R.choice(["3", "-1", ""])),
        ])})
        put(k="source", **{"in": R.choice(["github:", "GITHUB: ", "", " "]) + R.choice(["inkvolcano/casparcg-builds", "InkVolcano/CasparCG-Builds", "x/y", "a@b", word()])
                           + R.choice(["", "@x", "//", "/", " ", "@"])})
        h = R.choice(["1" * 64, "F" * 64, "abcdef0123456789" * 4, "1" * 63, "1" * 65, "١" * 64])
        put(k="sha", **{"in": R.choice(["%s  app.zip", "%s\tapp.zip", "  %s  app.zip  ", "%s *dir/sub\\app.zip", "# %s  app.zip", "%s  App.zip", "%sapp.zip",
                                        "%s  other.zip\n%s  app.zip"]).replace("%s", h, 2)})
        put(k="loglines", **{"in": log_text()})
        put(k="tag", **{"in": R.choice(["v", "V", "", " v"]) + "%d.%d.%d" % (R.randint(0, 9), R.randint(0, 9), R.randint(0, 9))
                        + R.choice(["-stable", "-STABLE", "-rc1", "-beta", "", "-stable-stable", "\n", "-"])})
        put(k="size", **{"in": R.choice(["%d%s" % (R.randint(0, 9999), R.choice("KMGT ")), "%.1f%s" % (R.uniform(0, 999), R.choice("KMG")),
                                         " %dK " % R.randint(0, 99), "x", "", ".5M", "1.2.3M", "%d" % R.randint(0, 99), "-3M", "1,5G"])})
        put(k="version", **{"in": R.choice(["%d.%d.%d" % (R.randint(0, 3), R.randint(0, 12), R.randint(0, 9)), "%d.%d" % (R.randint(0, 3), R.randint(0, 12)),
                                            "2.5.0 7a5e4e2 Stable", "master", "MASTER x", "", text(0, 8), "٢.5", " 2.4.3", "v2.4"])})
    for _ in range(150):
        values = {text(0, 6): text(0, 8) for _ in range(R.randint(0, 6))}
        put(k="serialise", **{"in": values})
        keys = ["LayoutPanel%d" % R.randint(0, 12), "PanelSpan_Library", "ShowEmptyPanels", "SimpleLayout", word(), text(0, 4)]
        doc = {R.choice(keys): R.choice([word(), "", "2", "true", None, 1, True, [], text(0, 5)]) for _ in range(R.randint(0, 5))}
        s = json.dumps(doc, ensure_ascii=R.random() < 0.5)
        if R.random() < 0.2:
            s = s[:R.randint(0, len(s))]
        put(k="deserialise", scope=R.choice(["panel", "simple", "x"]), **{"in": s})
    for _ in range(2000):
        put(k="xml", **{"in": xml_doc()})
    for _ in range(600):
        # The oracle picks the field (pick modulo the kind's fields) and
        # writes its path into the record.
        put(k="value", kind=R.choice(SCHEMA_KINDS), pick=R.randint(0, 999), **{"in": value_text()})
    for _ in range(200):
        cfg = "".join(R.choice([
            "<media-path>%s</media-path>" % R.choice(["./././media/", "media/", "  .\\data\\ ", "m", "", "C:/abs/", "\\\\srv\\x", "é/"]),
            "<data-path>%s</data-path>" % R.choice(["data/", " d ", ""]),
            "<template-path>%s</template-path>" % R.choice(["template/", "", "../t"]),
            "<font-path a=\"1\">fonts</font-path>", "<!-- %s -->" % word(), "<!-- unclosed ", "<log-path>log/</log-path>",
            "<media-path >m</media-path>", "<media-pathx>m</media-pathx>", "\n  ", "<paths>", "</paths>"]) for _ in range(R.randint(0, 8)))
        put(k="carry", folder=R.choice(["C:\\CasparCG\\CasparCG Server", "D:/x/", "", "/opt/casparcg", "C:\\a b\\"]), **{"in": cfg})
    qt_json_cases(put)
    return cases


# Item 331: what QJsonDocument reads and serde_json would not (or reads
# differently), for the two caspar-common readers that moved onto qt_json.
# A separate Random so the cases above stay as they were.
QJ = random.Random(331)


def qt_json_mutate(s):
    """One of Qt's JSON habits applied to valid JSON text."""
    pick = QJ.randrange(9)
    if pick == 0:  # an unknown escape is the character after the backslash
        i = s.find('"', 1)
        return s if i < 0 else s[:i + 1] + "\\q" + s[i + 1:]
    if pick == 1:  # a byte order mark before the document
        return "\ufeff" + s
    if pick == 2:  # a raw control character inside a string
        i = s.find('"', 1)
        return s if i < 0 else s[:i + 1] + QJ.choice(["\t", "\x01", "\n"]) + s[i + 1:]
    if pick == 3:  # a number Qt refuses
        return s.replace("1", "1e400", 1)
    if pick == 4:  # a trailing comma
        return s[:-1] + ",]" if s.endswith("]") else s[:-1] + ",}"
    if pick == 5:  # garbage after the document
        return s + QJ.choice([" x", "\x00", " ", "\n"])
    if pick == 6:  # Windows paths as the media scanner writes them
        return s.replace('":"', '":"C:\\CasparCG\\', 1)
    if pick == 7:  # a lone surrogate
        i = s.find('"', 1)
        return s if i < 0 else s[:i + 1] + "\\ud800" + s[i + 1:]
    return s


def qt_json_cases(put):
    keys = ["LayoutPanel1", "PanelSpan_Library", "ShowEmptyPanels", "SimpleLayout", "LayoutColumns"]
    for _ in range(300):
        doc = {QJ.choice(keys): QJ.choice(["a", "", "2", "true", None, 1, 1.5, True, "x\\y"]) for _ in range(QJ.randint(1, 4))}
        s = json.dumps(doc, separators=(",", ":"))
        if QJ.random() < 0.3:  # a repeated key: Qt keeps the last
            s = s[:-1] + ',"%s":"dup"}' % QJ.choice(keys)
        put(k="deserialise", scope=QJ.choice(["panel", "simple"]), **{"in": qt_json_mutate(s)})
    for _ in range(300):
        releases = []
        for _ in range(QJ.randint(0, 3)):
            assets = [{"name": QJ.choice(["CasparCG-Windows.zip", "casparcg_server_windows.ZIP", "linux.tar.gz", "x.zip"]),
                       "size": QJ.choice([123456, 0, 1.5, 1e16, -1, "12", None]),
                       "browser_download_url": "https://example.invalid/%d.zip" % QJ.randint(0, 99),
                       "digest": QJ.choice(["sha256:ABCDEF", "sha1:12", "", None])} for _ in range(QJ.randint(0, 2))]
            releases.append({"tag_name": QJ.choice(["v2.4.3-stable", "v2.5.0-rc1", "2.4", ""]),
                             "name": QJ.choice([" CasparCG 2.4.3 ", "", "Beta \u00e9"]),
                             "draft": QJ.random() < 0.2, "prerelease": QJ.random() < 0.3,
                             "published_at": QJ.choice(["2026-09-16T16:29:03Z", "2025-01-02T03:04:05Z", "", "nope"]),
                             "body": QJ.choice(["notes", "", "a\\nb"]), "assets": assets})
        put(k="github-releases", **{"in": qt_json_mutate(json.dumps(releases, separators=(",", ":")))})


def main():
    rules = rules_cases()
    with open(os.path.join(HERE, "rules_cases.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# Random (seeded %d) batch A cases for oracle/common_rules/rules_oracle.cpp; written by gen_cases.py.\n" % SEED)
        f.write("\n".join(rules) + "\n")
    cases = batch_cases()
    with open(os.path.join(HERE, "cases.jsonl"), "w", encoding="utf-8", newline="\n") as f:
        for c in cases:
            f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
    print("wrote %d batch A and %d batch B/C cases" % (len(rules), len(cases)))


if __name__ == "__main__":
    main()
