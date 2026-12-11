#!/usr/bin/env python3
"""Writes the item-187 fixtures: one folder per panel with fixture.sql (run on
the client's database after it is initialised) and, where the panel reads a
rundown, Show.xml (opened as with -r). Both clients get the same files at the
same path (see run.sh). Edit this script, not the generated files."""
import pathlib
from xml.sax.saxutils import escape

HERE = pathlib.Path(__file__).resolve().parent / "fixtures"

COMMON_SQL = """-- Written by make_fixtures.py.
DELETE FROM Configuration WHERE Name IN ('HideWhatsNew'{names});
INSERT INTO Configuration (Name, Value) VALUES ('HideWhatsNew', 'true');
INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath)
  VALUES ('Main', '127.0.0.1', 59999, '', '', 'Studio A', '', 'No', 3, 'PAL,PAL,PAL', 0, 0, '', '', '');
"""


def sql(config=None):
    config = config or {}
    names = "".join(f", '{n}'" for n in config)
    text = COMMON_SQL.format(names=names)
    for name, value in config.items():
        text += "INSERT INTO Configuration (Name, Value) VALUES ('{}', '{}');\n".format(
            name, value.replace("'", "''"))
    return text


def item(kind, label, name="", channel=1, layer=10, device="Main", **extra):
    lines = [f"<type>{kind}</type>"]
    if kind != "GROUP":
        lines.append(f"<devicename>{escape(device)}</devicename>")
    lines.append(f"<label>{escape(label)}</label>")
    if kind != "GROUP":
        lines.append(f"<name>{escape(name)}</name>")
    lines += [f"<channel>{channel}</channel>", f"<videolayer>{layer}</videolayer>"]
    children = extra.pop("children", None)
    for key, value in extra.items():
        lines.append(value if key.startswith("raw") else f"<{key}>{escape(str(value))}</{key}>")
    if children is not None:
        lines.append("<items>" + "".join(children) + "</items>")
    return "<item>" + "".join(lines) + "</item>"


def rundown(items):
    return ('<?xml version="1.0" encoding="UTF-8"?>\n<items><allowremotetriggering>false</allowremotetriggering>'
            + "".join(items) + "</items>\n")


def template_data(*pairs):
    return "<templatedata>" + "".join(
        f"<componentdata><id>{k}</id><value>{escape(v)}</value></componentdata>" for k, v in pairs) + "</templatedata>"


def invokes(*pairs):
    return ("<invokes>" + "".join(f"<invoke>{escape(f)}</invoke>" for f, _ in pairs) + "</invokes>"
            + "<invokelabels>" + "".join(f"<invokelabel>{escape(l)}</invokelabel>" for _, l in pairs)
            + "</invokelabels>")


def write(panel, config=None, show=None, extra_files=None, find=None):
    """One fixture folder. `panel` is the target, or `<target>@<state>` for
    another state of it (item 391: empty, playing, errors...)."""
    folder = HERE / panel
    folder.mkdir(exist_ok=True)
    (folder / "fixture.sql").write_text(sql(config))
    if find is not None:
        (folder / "find.txt").write_text(find + "\n")
    if show is not None:
        (folder / "Show.xml").write_text(show)
    for name, text in (extra_files or {}).items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


STRAP = item("TEMPLATE", "Name strap - Anna Smith", "STRAP", 2, 20,
             raw1=template_data(("f0", "Anna Smith"), ("f1", "Reporter")),
             raw2=invokes(("highlight()", "Highlight"), ("out()", "Out")))

SHOTBOX = ('<?xml version="1.0" encoding="UTF-8"?><items>'
           + item("MOVIE", "Ambience", "AMB", 1, 10)
           + item("STILL", "Station logo", "LOGO", 2, 30)
           + STRAP
           + item("AUDIO", "", "APPLAUSE", 3, 40)
           + "</items>")
write("shotbox", {"ShotboxItems": SHOTBOX})

write("trigger-banks", show=rundown([
    item("MOVIE", "Opener", "OPENER", 1, 10, triggerbank=1),
    item("STILL", "Station logo", "LOGO", 2, 30, triggerbank=2),
    STRAP.replace("<channel>2</channel>", "<channel>2</channel><triggerbank>4</triggerbank>"),
    item("MOVIE", "Not on a bank", "CLIP", 1, 10),
]))


def simple(kind, label, name, channel=1, layer=10, **extra):
    return item(kind, label, name, channel, layer, showinsimplemode="true", **extra)


write("simple-mode", {"SimpleMode": "true"}, show=rundown([
    simple("MOVIE", "Opener", "OPENER", simplemodenextbutton="true", simplemodeicon="star"),
    simple("MOVIE", "Bumper", "BUMPER"),
    simple("TEMPLATE", "Name strap", "STRAP", 2, 20,
           raw1=template_data(("f0", "Anna Smith")),
           raw2=invokes(("highlight()", "Highlight"), ("out()", "Out"))),
    simple("SEPARATOR", "Stings", "", simplemodewidth=2),
    simple("AUDIO", "Applause", "APPLAUSE", 3, 40),
    simple("AUDIO", "Drum roll", "DRUMROLL", 3, 40),
    simple("MOVIE", "Missing clip on a double-width key", "MISSING_CLIP", 2, 10, simplemodewidth=2),
    item("MOVIE", "Not in Simple Mode", "HIDDEN"),
]))

write("sheets")

FIND_SHOW = rundown([
    item("MOVIE", "Opener with Anna", "OPENER"),
    STRAP,
    item("GROUP", "Interview block", children=[
        item("TEMPLATE", "Question for anna", "QUESTION", 2, 20, raw1=template_data(("f0", "Anna, what happened?"))),
        item("STILL", "Background", "ANNA_BG", 1, 5),
    ]),
    item("MOVIE", "Closer", "CLOSER", note="Thank Anna at the end"),
])
write("find-replace", show=FIND_SHOW, find="anna")

write("readiness", show=rundown([
    item("MOVIE", "Opener", "OPENER"),
    item("MOVIE", "No clip chosen", ""),
    item("STILL", "On a server that is not set up", "LOGO", device="Backup"),
    item("TEMPLATE", "Strap with an empty field", "STRAP", 2, 20, raw1=template_data(("f0", ""))),
    item("MOVIE", "Switched off", "CLIP", disabled="true"),
]))

SHOW = rundown([item("MOVIE", "Opener", "OPENER"), STRAP])
write("rundown-versions", show=SHOW, extra_files={
    "Show.xml versions/Show 2026-12-09 181500.xml": rundown([item("MOVIE", "Opener", "OPENER")]),
    "Show.xml versions/Show 2026-12-10 071205.xml": SHOW.replace("Opener", "Opener (old)"),
    "Show.xml versions/Show 2026-11-30 093000.xml": rundown([]),
    "Show.xml versions/notes.txt": "Not a version: never listed.\n",
})

# Item 391: the other states of each panel. A `play` file lists the rows
# whose Play both harnesses press before the picture (the row turns green
# whether or not the server is there, in both clients).
write("shotbox@empty")
write("shotbox@playing", {"ShotboxItems": SHOTBOX}, extra_files={"play": "0 2\n"})
write("trigger-banks@empty", show=rundown([
    item("MOVIE", "Not on a bank", "CLIP", 1, 10),
]))
write("simple-mode@empty", {"SimpleMode": "true"}, show=rundown([
    item("MOVIE", "Not in Simple Mode", "HIDDEN"),
]))
write("find-replace@no-match", show=FIND_SHOW, find="zebra")
write("readiness@ready", show=rundown([
    item("MOVIE", "Opener", "OPENER"),
    STRAP,
]))
write("rundown-versions@empty", show=SHOW)
# The As-Run export: no log yet (the message box), and three days of logs
# (the day picker). run.sh writes the day files with today's dates into the
# fixture's AsRun folder, which `AsRunFolder` points at: fixed dates would be
# pruned once they are 30 days old.
write("as-run@empty", {"AsRunFolder": "/tmp/caspar-visual/as-run@empty/AsRun"},
      extra_files={"AsRun/.keep": ""})
write("as-run", {"AsRunFolder": "/tmp/caspar-visual/as-run/AsRun"},
      extra_files={"asrun-days": "3\n"})
print("fixtures written")
