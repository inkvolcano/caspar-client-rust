#!/usr/bin/env python3
"""Writes cases.jsonl for the caspar-ops differential check (item 175).

Random, but seeded, so the file and the golden it produces are stable. One
case a line, a JSON array whose first element names the rule set:

  ["find", text, find, with, matchCase, wholeWords, room]
      FindReplaceRules: matches, count, replaced, excerpt
  ["ready", items, servers, extra]
      ReadinessRules::check on items [id, label, device, channel, disabled]
      and servers {name: [known, connected, [locked channels]]}, then
      summary over those findings plus `extra` ([kind, item, text], the
      missing-media and sheet findings the window adds)
  ["versions", rundownPath, epochMs, fileNames, keep]
      RundownVersions: versionName, the dialog's saved text, versionTime of
      each name, versionsAmong, beyondKept
  ["shot", type, rows, from, to, count, offered, added, refused, items]
      ShotboxRules and the stored <items> document (QXmlStreamWriter)
  ["time", text, nowMs, lastLookMs]
      TimeTriggerRules: normalised, countdown, due
  ["asrun", line, server, epochMs, names, todayMs, keepDays]
      AsRun: words, fromCommand, csvLine, fileName, dateOf, expired
  ["watch", media, folder, seen, itemNames, seenText]
      WatchFolderRules: normaliseFolder, inFolder, fresh, gone, foldersOf,
      joinSeen, splitSeen
  ["tpl", pack, relativePath, cleanPathInput, sha]
      TemplateInstaller: isSafeSegment, isSafeRelativePath, isProtected,
      QDir::cleanPath, installFile (status, error, files written)

Times are UTC epoch milliseconds and the oracle runs with TZ=UTC (item 172
covers daylight saving). Run `python3 gen_cases.py`; it rewrites cases.jsonl
beside it.
"""
import json
import os
import random

SEED = 175
PER_KIND = 600

# Characters that have tripped ports before: Qt's per-code-unit case folding
# and letter tests, full case mapping (ß -> SS), UTF-16 order vs UTF-8 order
# (non-BMP vs U+E000..U+FFFF), Unicode spaces QChar::isSpace knows, digits
# that are not ASCII, controls XML cannot hold, and the AMCP/CSV/XML/path
# specials.
ASCII = "abcxyzABCXYZ019_ "
PUNCT = ".,-/\\\"'&<>%:;()+*?[]{}|=$#@!~`^"
UNICODE = [
    "é", "É", "ß", "ẞ", "İ", "ı", "ſ", "K", "Σ", "σ", "ς", "ﬃ", "Ω", "ω", "Å",
    "ä", "Ä", "ǅ", "ǆ", "Ǆ", "ŉ", "ǰ", "ΐ", "ﬀ", "й", "Й", "中", "文", "ア",
    "́", "̈", "٣", "²", "½", "Ⅻ", "１", "Ａ", "ａ",
    " ", " ", "　", " ", "​", "\u0085", "\u000b", "\u000c",
    "\t", "\n", "\r", "\r\n", "\u0001", "\u001f", "\u007f", "�", "﻿",
    "", "￯", "𝐀", "𝟘", "😀", "𐐀", "𐐨", "🎬",
]


def rnd_char(rng, weights=(6, 2, 2)):
    pick = rng.choices(("a", "p", "u"), weights=weights)[0]
    if pick == "a":
        return rng.choice(ASCII)
    if pick == "p":
        return rng.choice(PUNCT)
    return rng.choice(UNICODE)


def rnd_text(rng, lo=0, hi=12, weights=(6, 2, 2)):
    return "".join(rnd_char(rng, weights) for _ in range(rng.randint(lo, hi)))


def swap_case(rng, s):
    return "".join(c.swapcase() if rng.random() < 0.5 else c for c in s)


def slice_of(rng, s):
    if not s:
        return s
    a = rng.randrange(len(s))
    b = rng.randint(a + 1, min(len(s), a + 6))
    return s[a:b]


# ---------------------------------------------------------------- find/replace

def case_find(rng):
    words = [rnd_text(rng, 1, 6) for _ in range(rng.randint(0, 6))]
    seps = [" ", "_", "-", ".", "\n", "\r\n", "é", "", "1"]
    text = rng.choice(seps).join(words) if words else ""
    if rng.random() < 0.15:
        text = (text + " ") * rng.randint(5, 30)   # past the excerpt's room
    r = rng.random()
    if r < 0.55 and text:
        find = slice_of(rng, text)
        if rng.random() < 0.5:
            find = swap_case(rng, find)
    elif r < 0.65:
        find = ""
    else:
        find = rnd_text(rng, 1, 3)
    with_ = rng.choice(["", "X", "\\1", "$1", "%1", "&", rnd_text(rng, 0, 4)])
    room = rng.choice([80, 80, 80, 1, 2, 5, 10, 30])
    return ["find", text, find, with_, rng.random() < 0.5, rng.random() < 0.5, room]


# ------------------------------------------------------------------ readiness

def device_name(rng):
    return rng.choice([
        "", "Main", "main", "MAIN", "Backup", "Ä", "a", "B", "𝐀", "", "￯",
        "Server %1", "%2", "Main ", " Main", rnd_text(rng, 1, 5),
    ])


def case_ready(rng):
    names = list({device_name(rng) for _ in range(rng.randint(1, 6))})
    items = []
    for i in range(rng.randint(0, 12)):
        label = rng.choice(["Clip", "", "%1", "%2 lower", "50%", "a%3b", rnd_text(rng, 0, 8)])
        channel = rng.choice([0, 1, 2, 3, -1, 99, 2147483647, -2147483648])
        items.append([rng.choice([i, i, -1, 7]), label, rng.choice(names), channel, rng.random() < 0.2])
    servers = {}
    for n in names:
        if n and rng.random() < 0.85:
            servers[n] = [rng.random() < 0.8, rng.random() < 0.6,
                          sorted({rng.choice([1, 2, 3, 99, -1]) for _ in range(rng.randint(0, 3))})]
    extra = [[rng.choice([2, 3]), rng.randint(-1, 5), rnd_text(rng, 0, 5)] for _ in range(rng.choice([0, 0, 1, 3]))]
    return ["ready", items, servers, extra]


# ------------------------------------------------------------ rundown versions

def epoch_ms(rng, lo_year=1971, hi_year=2099):
    # Uniform over the years, any millisecond.
    lo = (lo_year - 1970) * 365 * 86400
    hi = (hi_year - 1970) * 365 * 86400
    return rng.randrange(lo, hi) * 1000 + rng.randrange(1000)


def stamp(rng):
    y, mo, d = rng.randint(1990, 2040), rng.randint(1, 12), rng.randint(1, 28)
    h, mi, s = rng.randint(0, 23), rng.randint(0, 59), rng.randint(0, 59)
    good = f"{y:04d}-{mo:02d}-{d:02d} {h:02d}{mi:02d}{s:02d}"
    r = rng.random()
    if r < 0.6:
        return good
    bad = [
        f"{y:04d}-02-30 {h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-13-{d:02d} {h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-{mo:02d}-{d:02d} 24{mi:02d}{s:02d}",
        f"{y:04d}-{mo:02d}-{d:02d} {h:02d}60{s:02d}",
        f"{y:04d}-{mo:02d}-{d:02d} {h:02d}{mi:02d}60",
        f"{y:04d}-{mo:02d}-{d:02d} {h:02d}{mi:02d}{s:01d}",
        f"{y:04d}-{mo:02d}-{d:02d}  {h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-{mo:02d}-{d:02d}T{h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-{mo:02d}-{d:02d} {h:02d}{mi:02d}{s:02d}".replace("0", "٠"),
        f"0000-{mo:02d}-{d:02d} {h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-02-29 {h:02d}{mi:02d}{s:02d}",
        f"{y:04d}-00-{d:02d} {h:02d}{mi:02d}{s:02d}",
    ]
    return rng.choice(bad)


def rundown_path(rng):
    return rng.choice([
        "/shows/Show.xml", "/shows/Show.final.xml", "/shows/Show", "/shows/.xml", "/shows/Show.",
        "/shows/Café Ü.xml", "/shows/a b/Show.XML", "/shows/Show.tar.gz.xml", "Show.xml", "/",
        "/shows/" + rnd_text(rng, 1, 6, (8, 1, 2)) + ".xml", "/shows/𝐀.xml", "/shows/..xml",
    ])


def case_versions(rng):
    path = rundown_path(rng)
    base = path.rsplit("/", 1)[-1]
    base = base[: base.rfind(".")] if "." in base else base
    names = []
    for _ in range(rng.randint(0, 22 if rng.random() < 0.2 else 14)):
        r = rng.random()
        if r < 0.7:
            ext = rng.choice([".xml", ".xml", ".XML", ".Xml", ".xml.bak", ".xmlx", ""])
            names.append(f"{base} {stamp(rng)}{ext}")
        elif r < 0.85:
            names.append(f"{swap_case(rng, base)} {stamp(rng)}.xml")
        else:
            names.append(rnd_text(rng, 0, 12))
    if names and rng.random() < 0.3:
        names.append(rng.choice(names))   # the same stamp twice
    keep = rng.choice([10, 10, 0, 1, 3, -1, 100])
    return ["versions", path, epoch_ms(rng, 1971, 2999), names, keep]


# --------------------------------------------------------------------- shotbox

TYPES = ["MOVIE", "STILL", "GROUP", "AUTOPLAYGATEWAY", "FOCUSGATEWAY", "COMMANDGATEWAY", "",
         "group", "TEMPLATE", "Movie", " GROUP", "HTML", "CUSTOMCOMMAND"]


def case_shot(rng):
    count = rng.choice([0, 1, 2, 3, 8, 9, -1])
    offered = rng.randint(0, 12)
    refused = rng.randint(0, offered)
    added = rng.randint(0, offered - refused)
    if rng.random() < 0.1:
        added = rng.randint(-3, 15)   # odd counts the panel never passes
    items = []
    for _ in range(rng.randint(0, 3)):
        fields = []
        for name in rng.sample(["type", "devicename", "label", "name", "channel", "layer", "data"], rng.randint(0, 5)):
            fields.append([name, rnd_text(rng, 0, 10, (4, 3, 3))])
        items.append(fields)
    return ["shot", rng.choice(TYPES), rng.randint(-2, 11), rng.randint(-2, 10), rng.randint(-2, 12),
            count, offered, added, refused, items]


# ------------------------------------------------------------- time triggers

def time_text(rng):
    r = rng.random()
    if r < 0.5:
        h, m, s = rng.randint(0, 25), rng.randint(0, 61), rng.randint(0, 61)
        form = rng.choice(["{h:02d}:{m:02d}:{s:02d}", "{h}:{m:02d}:{s:02d}", "{h:02d}:{m:02d}", "{h}:{m:02d}",
                           "{h}:{m}:{s}", "{h}:{m}", "{h:03d}:{m:02d}"])
        t = form.format(h=h, m=m, s=s)
    else:
        t = "".join(rng.choice("0123456789:::  .+-") for _ in range(rng.randint(0, 9)))
    if rng.random() < 0.15:
        t = rng.choice([" ", "\t", " ", "　", "\n"]) + t + rng.choice(["", " ", " "])
    if rng.random() < 0.05:
        t = t.replace("1", "١").replace("2", "２")
    return t


def case_time(rng):
    now = epoch_ms(rng, 2000, 2060)
    if rng.random() < 0.3:
        # Near midnight.
        now = (now // 86400000) * 86400000 + rng.choice([-1, 1]) * rng.randrange(120000)
    last = now - rng.choice([1000, 1000, 999, 1001, 0, -1000, 59000, 60000, 60001, 61000, 3600000, rng.randrange(-5000, 90000)])
    text = time_text(rng)
    if rng.random() < 0.4:
        # A time just around this look.
        sec = (now // 1000 + rng.randint(-3, 3)) % 86400
        text = f"{sec // 3600:02d}:{sec // 60 % 60:02d}:{sec % 60:02d}"
    return ["time", text, now, last]


# ---------------------------------------------------------------------- as-run

VERBS = ["PLAY", "play", "Play", "LOAD", "LOADBG", "STOP", "PAUSE", "RESUME", "CLEAR", "CG", "MIXER",
         "CALL", "INFO", "CLS", "SWAP", "Ｐlay", "PLAYX", ""]
CG_SUBS = ["ADD", "add", "PLAY", "STOP", "NEXT", "UPDATE", "REMOVE", "CLEAR", "INVOKE", "INFO", ""]


def target_word(rng):
    return rng.choice([
        "1", "1-10", "2-20", "0", "0-1", "-1", "1-", "-", "1-2-3", "01-010", "+1-+2", "1-a", "a", "",
        "2147483647-1", "2147483648", "1--1", "1-−1", "١-١", "１-１", "0x1", "1e1", "1.0", " 1", "\"1-10\"",
        "\" 1-10 \"", "\"1 -10\"", "1-10 ",
    ])


def amcp_word(rng):
    r = rng.random()
    if r < 0.4:
        return rng.choice(["AMB", "\"My Clip\"", "\"a \\\"b\\\" c\"", "\"\"", "[HTML]", "[html]", "DECKLINK",
                           "decklink", "1", "0", "AUTO", "auto", "LOOP", "MIX", "20", "\"https://x/y?a=1,b\"",
                           "\"line\\nbreak\"", "\"back\\\\slash\"", "\"unterminated"])
    return rnd_text(rng, 1, 6, (6, 2, 2)).replace(" ", "")


def case_asrun(rng):
    verb = rng.choice(VERBS)
    parts = [verb, target_word(rng)]
    if verb.upper() == "CG" or rng.random() < 0.1:
        parts.append(rng.choice(CG_SUBS))
    for _ in range(rng.randint(0, 5)):
        parts.append(amcp_word(rng))
    seps = [" ", " ", " ", "  ", "\t", " ", "　", " "]
    line = ""
    for i, p in enumerate(parts):
        line += (rng.choice(seps) if i else "") + p
    if rng.random() < 0.2:
        line = rng.choice([" ", "\r\n", "\t", "\n"]) + line + rng.choice([" ", "\r\n", "\n", ""])
    server = rng.choice(["Main", "", "Main, backup", "say \"hi\"", "line\nbreak", "cr\rhere", "Café", rnd_text(rng, 0, 6)])
    names = []
    for _ in range(rng.randint(0, 8)):
        r = rng.random()
        if r < 0.6:
            y, mo, d = rng.randint(1999, 2031), rng.randint(0, 13), rng.randint(0, 32)
            names.append(f"AsRun_{y:04d}-{mo:02d}-{d:02d}.csv")
        else:
            names.append(rng.choice(["AsRun_2026-1-1.csv", "asrun_2026-12-10.csv", "AsRun_2026-12-10.CSV",
                                     "AsRun_2026-12-10.csv.bak", "xAsRun_2026-12-10.csv", "AsRun_2026-12-10.csv\n",
                                     "AsRun_2026-02-29.csv", "AsRun_2024-02-29.csv", "AsRun_٢٠٢٦-١٢-١٠.csv",
                                     rnd_text(rng, 0, 10)]))
    keep = rng.choice([30, 30, 1, 0, -1, 365, 100000])
    return ["asrun", line, server, epoch_ms(rng, 1990, 2040), names, epoch_ms(rng, 1999, 2032), keep]


# ---------------------------------------------------------------- watch folder

def media_name(rng, folders):
    f = rng.choice(folders + [""])
    leaf = rng.choice(["CLIP", "clip_01", "Ä", "ß", "straße", "ǆ", "𝐀", "", "a b", rnd_text(rng, 1, 5, (6, 1, 2))])
    if rng.random() < 0.3:
        f = swap_case(rng, f)
    return (f + "/" if f else "") + leaf


def case_watch(rng):
    folders = ["INCOMING", "incoming/sub", "A/B", "Straße", "STRASSE", "Ä", "𝐀", "", "a b", "X"]
    media = []
    for _ in range(rng.randint(0, 10)):
        media.append([media_name(rng, folders), rng.choice(["MOVIE", "STILL", "AUDIO", "movie", "TEMPLATE", ""]),
                      rng.choice(["", "00:00:10:00"])])
    folder = rng.choice(folders + ["", " ", "/", "\\INCOMING\\", "//incoming//", " incoming/ ", " A/B　",
                                   "a/b/", rnd_text(rng, 0, 6)])
    seen = [rng.choice([m[0] for m in media] + ["", "x"]) if media and rng.random() < 0.7 else rnd_text(rng, 0, 5)
            for _ in range(rng.randint(0, 4))]
    item_names = [media_name(rng, folders) for _ in range(rng.randint(0, 5))]
    seen_text = rng.choice(["\n".join(seen), " a \n\nA\n b\r\nB ", "", "\n\n", rnd_text(rng, 0, 20)])
    return ["watch", media, folder, seen, item_names, seen_text]


# ----------------------------------------------------------- template installer

DEVICES = ["con", "CON", "prn", "aux", "nul", "com1", "COM9", "lpt1", "LPT9", "com0", "com10", "conin$", "clock$"]


def segment(rng):
    r = rng.random()
    if r < 0.4:
        return rnd_text(rng, 1, 6, (8, 2, 2))
    if r < 0.6:
        return rng.choice(DEVICES) + rng.choice(["", ".html", ".tar.gz", "x", " ", "."])
    return rng.choice(["css", "a.css", "index.html", "project.js", "PROJECT.JS", "extensions.json", ".", "..",
                       "...", ".hidden", "a.", "a ", " a", "C:", "a:b", "a*b", "a?b", "(a)+b", "Ä", "𝐀",
                       "٣", "á", " ", "a\tb", ""])


def rel_path(rng):
    parts = [segment(rng) for _ in range(rng.choice([1, 1, 2, 3, 8, 9]))]
    sep = rng.choice(["/", "/", "\\"])
    p = sep.join(parts)
    if rng.random() < 0.1:
        p = rng.choice(["/", "\\", "//"]) + p
    if rng.random() < 0.05:
        p += "/"
    return p


def case_tpl(rng):
    pack = segment(rng) if rng.random() < 0.7 else rng.choice(["pack", "Pack 1", "my-pack_2"])
    path = rel_path(rng)
    clean = rng.choice([path, "/" + path, "a/./b/../c", "../a", "/../a", "a//b/", "./", "", "a/../..", "/a/b/../../.."])
    sha = rng.choice(["", "", "", "11f6ad8ec52a2984abaafd7c3b516503785c2072",
                      "11F6AD8EC52A2984ABAAFD7C3B516503785C2072", " 11f6ad8ec52a2984abaafd7c3b516503785c2072\n",
                      "0000000000000000000000000000000000000000", "x"])
    return ["tpl", pack, path, clean, sha]


def main():
    rng = random.Random(SEED)
    makers = [case_find, case_ready, case_versions, case_shot, case_time, case_asrun, case_watch, case_tpl]
    lines = []
    for make in makers:
        for _ in range(PER_KIND):
            lines.append(json.dumps(make(rng), ensure_ascii=True))
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "cases.jsonl"), "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {len(lines)} cases")


if __name__ == "__main__":
    main()
