#!/usr/bin/env python3
"""Writes the random (seeded) case files for the sheets differential check (item 176).

The hand-written cases in crates/caspar-sheets/tests/golden/<mode>.cases pin what
somebody thought of. These are the ones nobody thought of: sheet data with every
kind of text in it (unicode from every plane, combining marks, right-to-left,
zero-width and control characters, quotes and backslashes, formulas kept as text),
empty and ragged rows, keys that differ only in case, and one sheet of a few
thousand rows. They go through the same oracle modes as the hand-written cases:

  json        QJsonDocument compact and indented output of random documents
  variant     QJsonValue::toVariant().toString() of random scalars
  rows        SheetDataResolver::rowsFromCacheJson / rowsFromApiJson
  connection  SheetDataResolver::parseConnection on random template HTML
  relay       RelayClient: manifests, GitHub trees, pack paths, assignments
  strain      quota accounting, external reports, strainReport
  panel       the Sheets panel's componentData XML and extensions.json
  server      SheetCacheServer: random sheets posted and read back over a socket

It also writes oracle/common_rules/sheets_random_cases.txt: random run sheet
start times (RunSheetRules), live run sheet states and picks (LiveRunSheetRules)
and relay check-in decisions (CheckInTarget), which oracle/common_rules/run.sh
runs through the original headers.

Run `python3 oracle/sheets/gen_cases.py`; it rewrites
crates/caspar-sheets/tests/golden/random/<mode>.cases.gz. Then
`oracle/sheets/build.sh <casparcg-client>` writes the golden files beside them,
and `CASPARCG_CLIENT=<casparcg-client> oracle/common_rules/run.sh` the rules one.
"""
import gzip
import json
import os
import random

SEED = 176
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "crates", "caspar-sheets", "tests", "golden", "random")

# ---- text ----

PIECES = [
    "a", "Z", "0", "9", " ", "  ", "-", "_", ".", ",", ";", ":", "=", "+", "/", "#", "%", "&",
    "<", ">", "'", '"', "\\", "{", "}", "[", "]", "(", ")", "@", "!", "?", "*", "$",
    "é", "ß", "Ü", "ñ", "ø", "£", "€", "–", "—", "…", " ", "­",
    "中", "文", "日本", "한국어", "Ελλάδα", "русский", "עברית", "العربية", "हिन्दी", "ไทย",
    "́", "é", "​", "‍", "‎", "‏", "‮", "﻿", "￿", "�",
    "😀", "👍🏽", "👨‍👩‍👧", "🇳🇱", "𝄞", "𠀀",
    "\t", "\n", "\r\n", "\x01", "\x1f", "\x7f",
]
FORMULAS = [
    "=SUM(A1:A3)", "=A1&\" \"&B1", "=IF(B2>0,\"yes\",\"no\")", "'=not a formula", "+31 6 1234",
    "-", "@mention", "=HYPERLINK(\"https://x.example\",\"x\")", "=1/0", "#REF!", "#N/A",
    "TRUE", "FALSE", "null", "0", "00123", "1e5", "1,5", "12:30", "2026-12-10", "NaN", "-0",
]


def text(rng, longest=12, allow_controls=True):
    """A random string: usually short, sometimes empty, sometimes a formula."""
    roll = rng.random()
    if roll < 0.08:
        return ""
    if roll < 0.2:
        return rng.choice(FORMULAS)
    pieces = PIECES if allow_controls else [p for p in PIECES if p not in ("\t", "\n", "\r\n", "\x01", "\x1f", "\x7f")]
    return "".join(rng.choice(pieces) for _ in range(rng.randint(1, longest)))


def key(rng, longest=6):
    """A random object key, without the two things where Qt 6.4's parser does
    what the port does not copy (DIFFERENCES.md):

    - a byte order mark at the start: Qt drops the mark but files the key where
      the marked text would sort, so the object cannot find its own key;
    - characters from U+E000 to U+FFFF (U+FFFD, full-width forms): a key read
      without escapes is ordered by code point, one with escapes by UTF-16, so
      next to a key holding an emoji its place depends on how it was written.
    """
    return "".join(c for c in text(rng, longest) if not "\ue000" <= c <= "\uffff")


def word(rng, longest=8):
    """Something to name a column, tab or pack: letters mostly, some unicode."""
    alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_ -ÉÜßé中😀"
    w = "".join(rng.choice(alphabet) for _ in range(rng.randint(1, longest)))
    return w


def number(rng):
    return rng.choice([
        0, 1, -1, rng.randint(-1000, 1000), rng.randint(-2**53, 2**53), 2**53 + 1, 2**63, -2**63,
        12345678901234567890, 0.5, -0.0, 1e21, 1e20, 1e-7, 5e-324, 1.7976931348623157e308,
        0.1 + 0.2, rng.uniform(-1e6, 1e6), rng.uniform(-1, 1), round(rng.uniform(0, 100), 2),
        1733800000000.5, 1e15, 1e16, 1e17, 9.2e18, 9.3e18,
    ])


def scalar(rng):
    roll = rng.random()
    if roll < 0.45:
        return text(rng)
    if roll < 0.8:
        return number(rng)
    if roll < 0.9:
        return rng.choice([True, False])
    return None


def value(rng, depth=0):
    roll = rng.random()
    if depth < 3 and roll < 0.15:
        return [value(rng, depth + 1) for _ in range(rng.randint(0, 4))]
    if depth < 3 and roll < 0.3:
        return {key(rng): value(rng, depth + 1) for _ in range(rng.randint(0, 4))}
    return scalar(rng)


def dumps(v):
    # Python writes the JSON; ensure_ascii varies so both \u escapes and raw UTF-8 are read.
    return json.dumps(v, ensure_ascii=random.random() < 0.3, separators=(",", ":"), allow_nan=False)


def esc(data):
    """The oracle's case escapes (\\r \\n \\t \\\\ \\xNN), and '|' as \\x7c so a field
    never splits. UTF-8 above ASCII stays as it is, except a byte order mark."""
    if isinstance(data, str):
        data = data.encode("utf-8")
    named = {0x5C: b"\\\\", 0x0D: b"\\r", 0x0A: b"\\n", 0x09: b"\\t", 0x7C: b"\\x7c"}
    out = bytearray()
    for c in data:
        if c in named:
            out += named[c]
        elif c < 0x20 or c == 0x7F:
            out += b"\\x%02x" % c
        else:
            out.append(c)
    # A byte order mark is written escaped: QString::fromUtf8 drops one at the
    # start of a case line, so the oracle would never see it.
    return out.decode("utf-8").replace("\ufeff", "\\xef\\xbb\\xbf")


# ---- modes ----

def json_cases(rng):
    cases = []
    for _ in range(80):
        root = rng.choice(["object", "object", "array"])
        if root == "object":
            doc = {key(rng): value(rng) for _ in range(rng.randint(0, 8))}
        else:
            doc = [value(rng) for _ in range(rng.randint(0, 8))]
        cases.append(esc(dumps(doc)))
    # Duplicate keys (the last one wins in Qt) and keys differing only in case.
    for _ in range(8):
        k = word(rng)
        cases.append(esc('{"%s":1,"%s":2,"%s":3}' % (k, k.lower(), k)))
    # Not quite JSON: Qt reads none of these and writes an empty document.
    for bad in ['{"a":1,}', '[1,2', '{"a":NaN}', "{'a':1}", '{"a":"\\x41"}', '"just a string"', "", " ", '{"a":1}{"b":2}',
                '[1e400]', '[-1e400]', '{"a":01}']:
        cases.append(esc(bad))
    return cases


def variant_cases(rng):
    cases = []
    for _ in range(40):
        cases.append(esc(dumps([scalar(rng) for _ in range(rng.randint(1, 12))])))
    for _ in range(10):
        cases.append(esc(dumps([number(rng) for _ in range(10)])))
    return cases


def sheet_columns(rng):
    columns = []
    for _ in range(rng.randint(1, 8)):
        roll = rng.random()
        if roll < 0.1:
            columns.append("")
        elif roll < 0.2 and columns:
            columns.append(rng.choice(columns).lower())
        elif roll < 0.25 and columns:
            columns.append(rng.choice(columns))  # a repeated header
        else:
            columns.append(word(rng).upper() if rng.random() < 0.7 else key(rng, 5))
    return columns


def cache_sheet(rng, rows, columns):
    sheet = []
    for _ in range(rows):
        roll = rng.random()
        if roll < 0.08:
            sheet.append({})  # an empty row
            continue
        row = {}
        for c in columns:
            if rng.random() < 0.15:
                continue  # a missing cell
            row[c] = scalar(rng) if rng.random() < 0.3 else text(rng)
        if rng.random() < 0.05:
            row[key(rng, 4)] = text(rng)  # a key nobody declared
        sheet.append(row)
    return sheet


def api_sheet(rng, rows, columns):
    values = [list(columns)]
    for _ in range(rows):
        roll = rng.random()
        if roll < 0.08:
            values.append([])  # an empty row
            continue
        length = len(columns) if roll > 0.3 else rng.randint(0, len(columns) + 2)  # ragged
        values.append([text(rng) if rng.random() < 0.9 else scalar(rng) for _ in range(length)])
    doc = {"values": values}
    if rng.random() < 0.6:
        doc = {"range": "%s!A1:%s%d" % (word(rng), chr(ord("A") + len(columns)), rows + 1), "majorDimension": "ROWS", **doc}
    return doc


def rows_cases(rng):
    cases = []
    for _ in range(50):
        columns = sheet_columns(rng)
        cases.append("cache|" + esc(dumps(cache_sheet(rng, rng.randint(0, 12), columns))))
    for _ in range(50):
        columns = sheet_columns(rng)
        cases.append("api|" + esc(dumps(api_sheet(rng, rng.randint(0, 12), columns))))
    # Things that are not sheets.
    for bad in ["[1,2,3]", '[["a"]]', '{"values":"x"}', '{"values":[["A"],"row"]}', '{"values":[[1,2],[3,4]]}',
                '[{"A":[1]},{"B":{"c":1}}]', "null", "[null,{}]"]:
        cases.append(rng.choice(["cache|", "api|"]) + esc(bad))
    # Huge sheets: thousands of rows, as a season's fixtures list would be.
    columns = ["ID", "NAME", "TEAM", "NUMBER", "NOTE", "ÜNÏ", "FORMULA"]
    big = []
    for n in range(2500):
        big.append({"ID": str(n), "NAME": text(rng, 4, False), "TEAM": word(rng), "NUMBER": rng.randint(0, 99),
                    "NOTE": text(rng, 6), "ÜNÏ": "😀" * (n % 3), "FORMULA": "=A%d*2" % (n + 2)})
    cases.append("cache|" + esc(dumps(big)))
    values = [columns] + [[str(n), text(rng, 4, False), word(rng), str(n % 99), text(rng, 6), "é", "=A%d" % n]
                          for n in range(2500)]
    cases.append("api|" + esc(dumps({"values": values})))
    return cases


def connection_cases(rng):
    cases = []
    for _ in range(60):
        fields = []
        quote = rng.choice(['"', "'", '"', ""])
        if rng.random() < 0.85:
            fields.append(("tab", rng.choice([word(rng).upper(), text(rng, 4, False), ""])))
        if rng.random() < 0.4:
            fields.append(("sets", rng.choice([word(rng).upper(), word(rng).upper() + ":digit",
                                               word(rng) + ": DIGIT ", "", ":digit"])))
        for _ in range(rng.randint(0, 5)):
            fields.append((rng.choice([word(rng).lower(), text(rng, 3, False)]),
                           rng.choice([str(rng.randint(-5, 40)), " %d " % rng.randint(0, 9), word(rng), "", "1.5", "１２"])))
        sep = rng.choice([", ", ",", " ,\n  ", ",\r\n"])
        body = sep.join("%s%s%s%s: %s%s%s" % (quote, k.replace(quote, "") if quote else k, quote, rng.choice(["", " "]),
                                              quote, v.replace(quote, "") if quote else v, quote) for k, v in fields)
        decl = "window.sheetConnection%s=%s{ %s }%s" % (rng.choice(["", " "]), rng.choice(["", " "]), body,
                                                        rng.choice([";", "", " ;"]))
        before = rng.choice(["", "<html><head>", "\ufeff", "<!-- %s -->" % text(rng), "<script>var x = 1;</script>"])
        after = rng.choice(["", "</html>", "<script>window.sheetConnection = { \"tab\": \"SECOND\" };</script>"])
        html = "%s<script>%s</script>%s" % (before, decl, after)
        if rng.random() < 0.1:
            html = html.replace("<script>", "<SCRIPT type=\"text/javascript\">", 1)
        cases.append(esc(html))
    return cases


def pack_name(rng):
    return rng.choice(["SEVILLE", "LYON", "MARSEILLE", word(rng).upper(), word(rng), "", ".hidden", "a b", "Ünï", "😀",
                       "..", "bad:name", "CON"])


def relay_cases(rng):
    cases = []
    for _ in range(30):
        packs = []
        for _ in range(rng.randint(0, 5)):
            p = {}
            if rng.random() < 0.9:
                p["name"] = pack_name(rng)
            if rng.random() < 0.8:
                p["version"] = rng.choice(["v1", "", text(rng, 4), word(rng)])
            if rng.random() < 0.8:
                p["files"] = [{"path": text(rng, 5)} for _ in range(rng.randint(0, 4))] if rng.random() < 0.9 else "x"
            if rng.random() < 0.1:
                p = rng.choice([[], "pack", 3])
            packs.append(p)
        doc = {"relay": text(rng, 4), "packs": packs} if rng.random() < 0.9 else {"packs": rng.choice([{}, "x", None])}
        cases.append("manifest|" + esc(dumps(doc)))
    for _ in range(30):
        tree = []
        for _ in range(rng.randint(0, 12)):
            depth = rng.randint(0, 3)
            parts = [pack_name(rng) if i == 0 else rng.choice([word(rng), text(rng, 3, False), "..", ".", ""])
                     for i in range(depth + 1)]
            path = "/".join(parts) + rng.choice(["", ".html", ".css", "/"])
            tree.append({"path": path, "type": rng.choice(["blob", "blob", "tree", "commit", ""])})
        cases.append("tree|" + esc(dumps({"sha": "x", "truncated": rng.random() < 0.1, "tree": tree})))
    for _ in range(40):
        parts = [rng.choice([pack_name(rng), word(rng), "..", ".", "", "x.html"]) for _ in range(rng.randint(1, 4))]
        cases.append("packof|" + esc(rng.choice(["", "/", "\\"]) + "/".join(parts)))
    machines = ["*", "somebody-else-entirely", "", "ANOTHER-HOST", "😀"]
    for _ in range(30):
        assigned = {}
        for _ in range(rng.randint(0, 3)):
            assigned[rng.choice(machines)] = rng.choice([
                [pack_name(rng) if rng.random() < 0.8 else " %s " % pack_name(rng) for _ in range(rng.randint(0, 4))],
                pack_name(rng), None, 3, [], [1, None, "X"],
            ])
        kind = rng.choice(["assigned", "forthis", "names"])
        if kind == "forthis" and rng.random() < 0.5:
            cases.append("env|RelayPacks|" + ",".join(rng.choice([" %s " % pack_name(rng), pack_name(rng), ""])
                                                      for _ in range(rng.randint(0, 4))).replace("|", ""))
            cases.append("env|RelayPacksLocal|" + rng.choice(["true", "false", ""]))
        cases.append(kind + "|" + esc(dumps(assigned)))
    for _ in range(25):
        url = rng.choice([
            "https://relay.example/relay.php", "  https://relay.example/relay.php?site=%d  " % rng.randint(1, 9),
            "github:%s/%s" % (word(rng), word(rng)), "GitHub:%s/%s@%s" % (word(rng), word(rng), word(rng)),
            "github:owner/repo/@ %s" % word(rng), "github:", "github:/", "ftp://x", "", "github:o/r@feature/%s" % word(rng),
            "https://ünï.example/r.php", "http://[::1]:8080/relay.php",
        ])
        cases.append("env|RelayUrl|" + url.replace("|", ""))
        for name in ["RelayGitHubApi", "RelayPollMinutes", "RelayFilesPerPoll", "RelayCheckInHeartbeat", "RelayEnabled"]:
            if rng.random() < 0.4:
                cases.append("env|%s|%s" % (name, rng.choice([
                    "", "0", "-5", "7", "abc", " 3 ", "99999", "1.5", "true", "false", "https://ghe.example/api/v3//"])))
        cases.append("source")
    return cases


def strain_cases(rng):
    cases = []
    sheets = ["SHEET_%d" % n for n in range(6)]
    keys = ["KEY_ONE", "KEY_TWO", "KEY_ÜNÏ", ""]
    for n, sheet in enumerate(sheets[:4]):
        proxy = rng.choice(["", "", "https://proxy.example/"])
        cases.append("project|%s|%s|%s%s" % (rng.choice(["SEVILLE", "LYON", "Ünï", "😀 show", "a,b"]) + str(n), sheet,
                                            rng.choice(keys), "|" + proxy if proxy else ""))
    for _ in range(150):
        roll = rng.random()
        if roll < 0.35:
            cases.append("client|" + rng.choice(sheets + ["", "SHEET_UNKNOWN"]))
        elif roll < 0.6:
            cases.append("templateread|" + rng.choice(sheets + [""]))
        elif roll < 0.7:
            cases.append("proxyread|" + rng.choice(sheets))
        elif roll < 0.88:
            report = {}
            if rng.random() < 0.8:
                report["source"] = rng.choice(["connector", "", text(rng, 4, False), "client"])
            if rng.random() < 0.8:
                report["host"] = rng.choice(["box", "", word(rng), "😀"])
            if rng.random() < 0.6:
                report["windowSeconds"] = rng.choice([30, 60, -5, 0, 1.5, "60"])
            if rng.random() < 0.9:
                entries = []
                for _ in range(rng.randint(0, 4)):
                    e = {}
                    if rng.random() < 0.9:
                        e["spreadsheetId"] = rng.choice(sheets + ["", "OTHER"])
                    for field in ["reads", "clientReads", "templateReads"]:
                        if rng.random() < 0.5:
                            e[field] = rng.choice([0, 1, 5, 40, -3, 4.9, "7", None, 10**12])
                    entries.append(e)
                report["sheets"] = entries
            cases.append("external|" + esc(dumps(report)))
        elif roll < 0.92:
            cases.append("env|SheetsQuotaPerMinute|" + rng.choice(["", "60", "90", "-1", "0", "abc", "300"]))
        elif roll < 0.96:
            cases.append("usage")
        else:
            cases.append("report")
    cases += ["usage", "report"]
    return cases


def panel_cases(rng):
    cases = []
    for _ in range(60):
        pairs = []
        for _ in range(rng.randint(0, 6)):
            roll = rng.random()
            if roll < 0.1:
                pairs.append(text(rng, 4))  # no '='
            elif roll < 0.15:
                pairs.append("=" + text(rng, 4))
            else:
                pairs.append("%s%s=%s" % (rng.choice(["", " "]), word(rng), text(rng)))
        cases.append("xml|" + esc(",".join(pairs)))
    for _ in range(30):
        tabs = {}
        for _ in range(rng.randint(0, 4)):
            def action():
                a = {}
                for field, make in [("label", lambda: text(rng)), ("color", lambda: rng.choice(["#ff0000", "", "red", text(rng, 3)])),
                                    ("template", lambda: "%s/%s" % (word(rng), word(rng))),
                                    ("channel", lambda: rng.choice([1, 2, "3", 1.5, -1, None, 0])),
                                    ("layer", lambda: rng.choice([10, 20, "x", 2.5, 99999, None])),
                                    ("data", lambda: "%s={%s}" % (word(rng), word(rng).upper())),
                                    ("action", lambda: rng.choice(["play", "toggle", "stop", "", 3, None]))]:
                    if rng.random() < 0.7:
                        a[field] = make()
                return a
            tab = {}
            if rng.random() < 0.8:
                tab["rowButtons"] = [action() for _ in range(rng.randint(0, 3))]
            if rng.random() < 0.8:
                tab["standalone"] = [action() for _ in range(rng.randint(0, 3))]
            tabs[rng.choice([word(rng).upper(), text(rng, 4), ""])] = tab
        cases.append("ext|" + esc(dumps({"version": 1, "tabs": tabs})))
    return cases


def percent(text_value, rng):
    out = []
    for b in text_value.encode("utf-8"):
        c = chr(b)
        if c.isalnum() and b < 0x80 or c in "-_.~":
            out.append(c if rng.random() < 0.9 else "%%%02X" % b)
        elif c == " " and rng.random() < 0.5:
            out.append("+")
        else:
            out.append("%%%02X" % b)
    return "".join(out)


def server_cases(rng):
    cases = []
    ids = ["S1", "S2", "1BxiMVs0XRA5nFMdKvBdBZjgmUUqptlbs74OgvE2upms", "a.b", "Ünï", "😀", "../evil", "a/b", "", "a b", "x%y"]
    tabs = ["1", "0", "LINEUP", "Tab 2", "Ünï", "../x", "", "99999999"]
    posted = []
    for _ in range(45):
        roll = rng.random()
        sid = rng.choice(ids)
        tab = rng.choice(tabs)
        target = rng.choice(["/local_server.php", "/cache", "/", "/sheet_cache.php"])
        query = "spreadsheetId=%s&sheetNumber=%s" % (percent(sid, rng), percent(tab, rng))
        if rng.random() < 0.15:
            query = "sheetNumber=%s&spreadsheetId=%s" % (percent(tab, rng), percent(sid, rng))
        if roll < 0.45:
            columns = sheet_columns(rng)
            body = dumps(cache_sheet(rng, rng.randint(0, 6), columns)) if rng.random() < 0.85 else rng.choice(
                ["", "not json", "{}", "[]", text(rng, 8, False)])
            via = "&via=client" if rng.random() < 0.2 else ""
            cases.append("req|" + esc("POST %s?%s%s HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: <auto>\r\n\r\n"
                                      % (target, query, via)) + esc(body))
            posted.append((sid, tab, target, query))
        elif roll < 0.9:
            if posted and rng.random() < 0.7:
                sid, tab, target, query = rng.choice(posted)
            cases.append("req|" + esc("GET %s?%s HTTP/1.1\r\nHost: x\r\n\r\n" % (target, query)))
        elif roll < 0.95:
            cases.append("count")
        else:
            cases.append("req|" + esc("%s %s?%s HTTP/1.1\r\n\r\n" % (rng.choice(["PUT", "DELETE", "OPTIONS", "HEAD"]), target, query)))
    # A big sheet over the wire, and back.
    big = cache_sheet(rng, 1500, ["ID", "NAME", "ÜNÏ", "NOTE"])
    cases.append("req|" + esc("POST /cache?spreadsheetId=BIG&sheetNumber=1 HTTP/1.1\r\nContent-Length: <auto>\r\n\r\n") + esc(dumps(big)))
    cases.append("req|" + esc("GET /cache?spreadsheetId=BIG&sheetNumber=1 HTTP/1.1\r\n\r\n"))
    cases += ["count", "clear", "count"]
    return cases


def rules_cases(rng):
    """Lines for oracle/common_rules (tab-separated): the run sheet's start
    times, the live run sheet's state and picks, and the relay check-in rules."""
    lines = []
    for _ in range(120):
        hard_out = rng.choice([-1, -1, -5, 0, 1, 86399, 86400, 90000, rng.randint(0, 86399)])
        lengths = []
        for _ in range(rng.randint(0, 25)):
            lengths.append(rng.choice([-1, 0, 0.5, 1.5, 0.04, 10, 30, 59.5, 59.96, 3599.6, 3600, 86400, 200000,
                                       round(rng.uniform(0, 600), 3), rng.uniform(0, 7200)]))
        lines.append("\t".join(["runsheet.starts", str(hard_out)] + [repr(l) for l in lengths]))
    now = 1_000_000
    for _ in range(80):
        on_air = rng.random() < 0.5
        lines.append("\t".join(str(v) for v in [
            "live.liveState", "true" if on_air else "false",
            rng.choice([0, 5, 15, 59.9, 60, 70, -1, round(rng.uniform(0, 120), 2)]),
            rng.choice([0, 60, 30, -1, round(rng.uniform(0, 120), 2)]),
            "true" if rng.random() < 0.3 else "false",
            rng.choice([-1, 0, now - 4000, now - 10000, now - 11000, now + 5000, now - rng.randint(0, 120000)]),
            rng.choice([-1, 0, 10, 30, 60, round(rng.uniform(0, 90), 2)]),
            now]))
    for _ in range(60):
        rows = []
        for _ in range(rng.randint(0, 10)):
            rows.append("%s,%s,%s,%s" % (
                "true" if rng.random() < 0.4 else "false", "true" if rng.random() < 0.2 else "false",
                rng.choice([-1, 0, 5, 83, round(rng.uniform(0, 100), 1)]),
                rng.choice([-1, -1, 100, 500, 900, rng.randint(0, 2000)])))
        lines.append("\t".join(["live.pick", str(rng.randint(-2, len(rows) + 1))] + rows))
    urls = ["", " ", "https://host/relay.php", "  https://host/relay.php  ", "gh", "https://logbook.example/logbook.php",
            "https://api.github.com/repos/me/templates", "http://[::1]/relay.php", "https://ünï.example/relay.php"]
    tokens = ["", " ", "dl-token", " padded ", "ghp_secret", "relay-token", "tøkén"]
    for _ in range(80):
        lines.append("\t".join(["checkin.decide", rng.choice(["true", "false"]), rng.choice(urls), rng.choice(tokens),
                                rng.choice(urls), rng.choice(tokens)]))
    digests = ["", "abc", "abd", "ABC", " abc"]
    for _ in range(60):
        lines.append("\t".join(["checkin.reportFor", rng.choice(digests), rng.choice(digests),
                                str(rng.choice([-1, 0, 59, 60, 299, 300, 301, 3600, rng.randint(0, 100000)])),
                                str(rng.choice([-5, 0, 1, 5, 60, 1440]))]))
    for _ in range(40):
        base = rng.choice(urls + ["https://host/relay.php?site=2", "https://host/", "https://host/relay.php/",
                                  "https://host/logbook.php?x=1", "relay.php", "HTTPS://HOST/RELAY.PHP"])
        lines.append("\t".join(["checkin.endpointFor", base]))
    return lines


MODES = {
    "json": json_cases,
    "variant": variant_cases,
    "rows": rows_cases,
    "connection": connection_cases,
    "relay": relay_cases,
    "strain": strain_cases,
    "panel": panel_cases,
    "server": server_cases,
}


def main():
    os.makedirs(OUT, exist_ok=True)
    for mode, make in MODES.items():
        rng = random.Random("%d-%s" % (SEED, mode))
        random.seed("%d-%s-dumps" % (SEED, mode))
        lines = ["# Random cases for the %s mode (oracle/sheets/gen_cases.py, seed %d). Do not edit." % (mode, SEED)]
        lines += make(rng)
        for line in lines:
            assert "\n" not in line and "\r" not in line, (mode, line[:80])
        data = ("\n".join(lines) + "\n").encode("utf-8")
        with open(os.path.join(OUT, mode + ".cases.gz"), "wb") as f:
            f.write(gzip.compress(data, mtime=0))
        print("%s: %d cases" % (mode, len(lines) - 1))
    rng = random.Random("%d-rules" % SEED)
    rules = os.path.join(HERE, "..", "common_rules", "sheets_random_cases.txt")
    with open(rules, "w", encoding="utf-8") as f:
        f.write("# Random run sheet, live run sheet and relay check-in cases (oracle/sheets/gen_cases.py,\n"
                "# seed %d, item 176). Do not edit; oracle/common_rules/run.sh runs them.\n" % SEED)
        f.write("\n".join(rules_cases(rng)) + "\n")


if __name__ == "__main__":
    main()
