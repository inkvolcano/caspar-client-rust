#!/usr/bin/env python3
"""Seed inputs for the fuzz targets whose oracle inputs are lines or fields
of a golden file rather than files of their own.

    python3 fuzz/make_seeds.py [--if-known] [target ...]

Writes fuzz/corpus/<target>/seed-<n> (the corpus directory is not in git).
Targets whose seeds already are files list those directories in
fuzz/seeds/<target> instead. Run from anywhere; paths are relative to the
repository.
"""

import gzip
import hashlib
import json
import plistlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "crates"


def lines(path, skip_comments=True):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8", newline="\n") as f:
        for line in f:
            line = line.rstrip("\n")
            if skip_comments and (not line or line.startswith("#")):
                continue
            yield line


def config_texts():
    for line in lines(GOLDEN / "caspar-common/tests/golden/batch_c.jsonl.gz"):
        d = json.loads(line)
        if isinstance(d.get("in"), str) and "<" in d["in"]:
            yield d["in"].encode()


def sheets_bodies():
    for line in lines(GOLDEN / "caspar-sheets/tests/golden/rows.cases"):
        yield line.split("|", 1)[1].encode()


def json_docs():
    for line in lines(GOLDEN / "caspar-sheets/tests/golden/json.cases"):
        yield line.encode()
    yield from sheets_bodies()
    for line in lines(GOLDEN / "caspar-osc/tests/data/websocket.txt"):
        yield b"" if line == "-" else bytes.fromhex(line)
    for path in sorted((GOLDEN / "caspar-settings/tests/golden/ini-read").glob("*.push")):
        yield path.read_bytes()


def templates():
    for line in lines(GOLDEN / "caspar-sheets/tests/golden/connection.cases"):
        yield line.replace("\\n", "\n").replace("\\r", "\r").encode()


def qt_numbers():
    for line in lines(GOLDEN / "qtcompat/tests/golden/differential.txt.gz"):
        kind, arg = line.split("\t")[:2]
        if kind in ("tod", "toi"):
            yield b"" if arg == "-" else bytes.fromhex(arg)
        elif kind == "num":
            yield bytes.fromhex(arg)[::-1]  # the target reads little-endian
    for line in lines(GOLDEN / "qtcompat/tests/golden/numbers.txt.gz"):
        yield bytes.fromhex(line.split("\t")[0])[::-1]


def plists():
    samples = [
        {},
        {"General": {"a": 1}},
        {"layout.state": b"\x00\x00\x00\xff", "recent": ["a.xml", "b.xml"], "dark": True},
        {"x.y": 1.5, "when": "2026-12-10", "nested": {"k": [1, 2, {"z": "w"}]}},
        {"rect": "@Rect(0 0 10 20)", "size": "@Size(4 3)", "u": "caf\u00e9"},
    ]
    for sample in samples:
        yield plistlib.dumps(sample, fmt=plistlib.FMT_XML)
        yield plistlib.dumps(sample, fmt=plistlib.FMT_BINARY)


def gpi_scripts():
    # op, arg pairs (see fuzz_targets/gpi_box.rs): open, handshake answer,
    # set up ports, a GPI edge, a pulse, timeouts.
    yield bytes([0, 0, 2, ord("a"), ord("!"), 3, 0, 5, 0, 2, ord("i"), ord("8"), 14, 0])
    yield bytes([0, 0, 7, 1, 8, 2, 2, ord("1"), ord("1"), 2, ord("2"), ord("0"), 5, 0, 5, 0])
    yield bytes([0, 0, 10, 3, 12, 0, 3, 0, 6, 50, 5, 0, 3, 0, 15, 0, 12, 0])
    yield bytes([1, 0, 5, 0, 0, 0, 11, 4, 13, 1, 3, 0, 4, 0, 5, 0, 0, 0, 3, 0])


def command_lines():
    for args in [
        [], ["-f"], ["-m", "-r", "show.xml"], ["--rundown=show.xml"], ["-rshow.xml"],
        ["--sqlitepath", "/tmp/x.s3db"], ["-t"], ["--help"], ["-?"], ["-v", "-h"],
        ["--nope"], ["-", "--", "x"], ["-fm"], ["--fullscreen=1"], ["-r", "-f"],
        ["--help-all"], ["-é"], ["--style", "fusion"], ["-platform", "offscreen"],
    ]:
        yield "\0".join(args).encode()


def device_imports():
    yield (
        b'<?xml version="1.0"?>\n<servers>\n  <!-- main -->\n  <server>\n'
        b"    <name>Main</name><address>10.0.0.5</address><port>5250</port>\n"
        b"    <shadow>Yes</shadow><previewchannel>2</previewchannel>\n  </server>\n"
        b'  <server><name>B</name></server>\n</servers>\n'
    )
    yield b'<servers a="1"><server/></servers>'


TARGETS = {
    "qt_json": json_docs,
    "xml_stream": config_texts,
    "ptree_xml": config_texts,
    "settings_plist": plists,
    "sheets": lambda: [*sheets_bodies(), *templates()],
    "gpi_box": gpi_scripts,
    "preset_import": device_imports,
    "command_line": command_lines,
    "qt_numbers": qt_numbers,
}


def main(names):
    for name in names or TARGETS:
        out = ROOT / "fuzz" / "corpus" / name
        out.mkdir(parents=True, exist_ok=True)
        count = 0
        for data in TARGETS[name]():
            digest = hashlib.sha1(data).hexdigest()[:16]
            (out / f"seed-{digest}").write_bytes(data)
            count += 1
        print(f"{name}: {count} seeds in {out.relative_to(ROOT)}")


if __name__ == "__main__":
    names = sys.argv[1:]
    if names[:1] == ["--if-known"]:
        # From the workflow: targets without generated seeds are fine.
        names = [n for n in names[1:] if n in TARGETS]
        if not names:
            sys.exit(0)
        sys.argv[1:] = names
    unknown = [n for n in sys.argv[1:] if n not in TARGETS]
    if unknown:
        sys.exit(f"no generated seeds for {unknown}; known: {sorted(TARGETS)}")
    main(sys.argv[1:])
