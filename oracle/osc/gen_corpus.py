#!/usr/bin/env python3
"""Writes the inputs the OSC oracle and the Rust tests share.

Deterministic (fixed seed), so re-running it rewrites the same files. Run from
the repository root:  python3 oracle/osc/gen_corpus.py
"""
import json
import random
import struct

OUT = "crates/caspar-osc/tests/data/"
rng = random.Random(20261210)


def pad(b):
    b = b + b"\0"
    while len(b) % 4:
        b += b"\0"
    return b


def msg(address, tags="", args=()):
    out = pad(address)
    if tags is not None:
        out += pad(b"," + tags.encode())
    for a in args:
        out += a
    return out


def i32(v):
    return struct.pack(">I", v & 0xFFFFFFFF)


def i64(v):
    return struct.pack(">q", v)


def f32(v):
    return struct.pack(">f", v)


def f64(v):
    return struct.pack(">d", v)


def s(v):
    return pad(v)


def blob(data, declared=None):
    n = len(data) if declared is None else declared
    b = struct.pack(">I", n) + data
    while len(b) % 4:
        b += b"\0"
    return b


def bundle(*elements, tt=1):
    out = b"#bundle\0" + struct.pack(">Q", tt)
    for e in elements:
        out += struct.pack(">I", len(e)) + e
    return out


hand = [
    b"", b"x", b"\xff\xfe\xfd\xfc", b"/nope", b"#bundle",
    msg(b"/control/abc/play", "i", [i32(1)]),
    msg(b"/control/abc/stop", "i", [i32(0)]),
    msg(b"/controller/x", "i", [i32(1)]),
    msg(b"/channel/1/stage/layer/10/foreground/file/time", "ff", [f32(1.5), f32(10.0)]),
    msg(b"/a", None),
    msg(b"/a", ""),
    msg(b"/a", "TFNI"),
    msg(b"/a", "ihfdsS", [i32(-7), i64(-(2 ** 40)), f32(3.25), f64(-0.0), s(b"hello"), s(b"sym")]),
    msg(b"/a", "cmrt", [i32(65), i32(0x90407f00), i32(0x11223344), i64(5)]),
    msg(b"/a", "b", [blob(b"abc")]),
    msg(b"/a", "bi", [blob(b"abcde"), i32(9)]),
    msg(b"/a", "[ii]i", [i32(1), i32(2), i32(3)]),
    msg(b"/a", "[ii", [i32(1), i32(2)]),
    msg(b"/a", "ii]", [i32(1), i32(2)]),
    msg(b"/a", "x", [i32(1)]),
    msg(b"/a", "i", []),
    msg(b"/a", "d", [i32(1)]),
    msg(b"/a", "s", []),
    msg(b"/a", "s", [b"abcd"]),
    msg(b"/a", "s", [b"a\0bcdefg\0"[:8]]),
    msg(b"/a", "s", [b"a\0bc\0\0\0\0"]),
    msg(b"/a", "si", [b"a\0bc", i32(1)]),
    # blob size past the end: oscpack forgets to throw
    msg(b"/a", "b", [struct.pack(">I", 100)]),
    msg(b"/a", "bT", [struct.pack(">I", 100)]),
    msg(b"/a", "bi", [struct.pack(">I", 100)]),
    msg(b"/a", "bs", [struct.pack(">I", 100)]),
    msg(b"/a", "b", []),
    msg(b"/a", "bF", []),
    msg(b"/a", "b", [struct.pack(">I", 0xFFFFFFFD)]),
    msg(b"/a", "bi", [struct.pack(">I", 0xFFFFFFFD), i32(4)]),
    msg(b"/a", "bi", [struct.pack(">I", 0xFFFFFFFD)]),
    b"abc\0,i\0\0" + i32(3),
    b"\0\0\0\0,i\0\0" + i32(3),
    b"\0\0\0\0",
    b"\0abc,i\0\0" + i32(3),
    b"/a\0\0" + b"i\0\0\0" + i32(3),
    b"/a\0\0" + b",ii\0" + i32(3),
    b"/abc",
    b"/ab\0" + b",iii" + i32(1) + i32(2) + i32(3),
    b"/ab\0" + b",iii" + b"\0\0\0\0" + i32(1) + i32(2) + i32(3),
    b"/\xc3\xa9t\xc3\xa9\0\0\0" + b",s\0\0" + s(b"\xff\xfeok\xe2\x82"),
    msg(b"/s", "ssss", [s(b"\xe2\x82\xac"), s(b"\xf0\x9f\x8e\xa5x"), s(b"\xed\xa0\x80"), s(b"\xc0\xaf\xf8\x88\x80\x80\x80")]),
    msg(b"/s", "ss", [s(b"\xf4\x90\x80\x80"), s(b"a\x80\x80b\xe2\x82")]),
    msg(b"/s", "sss", [s(b"\xef\xbb\xbfbom"), s(b"\xf0\x9f\x8e"), s(b"\xe0\x80\x80\xf0\x80\x80\x80")]),
    msg(b"/\xc3\xa9t\xc3\xa9", "s", [s(b"\xff\xfeok\xe2\x82")]),
    msg(b"/%1%2/x", "i", [i32(1)]),
    bundle(),
    bundle(msg(b"/x", "i", [i32(1)]), msg(b"/y", "i", [i32(2)])),
    bundle(msg(b"/x", "i", [i32(1)]), msg(b"/x", "i", [i32(2)])),
    bundle(msg(b"/x", "i", [i32(1)]), b"", msg(b"/y", "i", [i32(2)])),
    bundle(msg(b"/x", "i", [i32(1)]), msg(b"/bad", "q", [i32(1)]), msg(b"/y", "i", [i32(2)])),
    bundle(msg(b"/x", "i", [i32(1)]), bundle(msg(b"/in", "s", [s(b"deep")])), msg(b"/y", "T")),
    bundle(msg(b"/x", "i", [i32(1)]), b"#bundlX\0" + i64(1), msg(b"/y", "T")),
    bundle(msg(b"/x", "i", [i32(1)]), b"#abc", msg(b"/y", "T")),
    bundle(msg(b"/x", "i", [i32(1)]))[:-4],
    bundle(msg(b"/x", "i", [i32(1)])) + b"\0\0",
    bundle(msg(b"/x", "i", [i32(1)])) + b"\0\0\0\0",
    bundle(msg(b"/x", "i", [i32(1)])) + b"\0\0\0\x08",
    b"#bundle\0" + i64(1) + struct.pack(">I", 6) + b"/x\0\0,\0",
    b"#bundle\0" + i64(1)[:4],
    b"#bundle\0" + i64(1) + struct.pack(">I", 0xFFFFFFFC),
    b"#bundle\0" + i64(1) + struct.pack(">I", 4) + b"#abc",
    b"#bundle\0" + i64(1) + struct.pack(">I", 8) + b"#bundle\0",
    b"#bundle\0" + i64(1) + struct.pack(">I", 16) + b"#bundle\0" + i64(9),
    b"#nope\0\0\0" + i64(1),
    msg(b"/control/a/b", "sT", [s(b"x")]),
]

# Random mutations of valid packets, to find whatever the list above missed.
TAGS = "ihfdsSbTFNIcmrt[]"


def random_arg(tag):
    if tag in "icmr":
        return i32(rng.randrange(-2**31, 2**31))
    if tag in "ht":
        return i64(rng.randrange(-2**63, 2**63))
    if tag == "f":
        return struct.pack(">I", rng.randrange(0, 2**32))
    if tag == "d":
        return struct.pack(">Q", rng.randrange(0, 2**64))
    if tag in "sS":
        return s(bytes(rng.choice(b"abc/\x80\xc3\xa9\xff\xe2\x82\xac") for _ in range(rng.randrange(0, 9))).replace(b"\0", b""))
    if tag == "b":
        return blob(bytes(rng.randrange(256) for _ in range(rng.randrange(0, 7))))
    return b""


def random_message():
    addr = rng.choice([b"/control/x/play", b"/channel/1/time", b"/a", b"/b/c", b""])
    tags = "".join(rng.choice(TAGS) for _ in range(rng.randrange(0, 6)))
    return msg(addr, tags, [random_arg(t) for t in tags])


def mutate(p):
    p = bytearray(p)
    for _ in range(rng.randrange(1, 4)):
        op = rng.randrange(4)
        if op == 0 and p:
            p[rng.randrange(len(p))] = rng.randrange(256)
        elif op == 1 and p:
            del p[rng.randrange(len(p)):]
        elif op == 2:
            p += bytes(rng.randrange(256) for _ in range(rng.choice([1, 4, 8])))
        elif op == 3 and len(p) > 4:
            i = rng.randrange(len(p) - 4)
            p[i:i + 4] = struct.pack(">I", rng.choice([0, 4, 8, 12, 16, 100, 0x7FFFFFFC, 0xFFFFFFFC]))
    return bytes(p)


fuzz = []
for n in range(1500):
    kind = rng.randrange(3)
    if kind == 0:
        p = random_message()
    elif kind == 1:
        p = bundle(*[random_message() for _ in range(rng.randrange(0, 4))])
    else:
        p = bundle(random_message(), bundle(random_message(), random_message()))
    if n % 3:
        p = mutate(p)
    fuzz.append(p)

with open(OUT + "packets.txt", "w") as f:
    f.write("# One OSC datagram per line, hex. Fed to oscpack by oracle/osc/osc_oracle.cpp.\n")
    for p in hand + fuzz:
        f.write((p.hex() or "-") + "\n")

# OscSender::send(address, port, path, value, useBundle) inputs.
# type: b(ool) d(ouble) f(loat) i(nt) s(tring) l(onglong: not a type OscSender sends)
sends = []
paths = [b"/a", b"/abc", b"/abcd", b"/control/xyz/play", b"", "/café".encode(), b"/n\0ul"]
values = [("b", "1"), ("b", "0"), ("i", "0"), ("i", "-1"), ("i", "2147483647"), ("d", "0.1"),
          ("d", "-0"), ("f", "1.5"), ("f", "3.14159"), ("s", ""), ("s", "abc"), ("s", "abcd"),
          ("s", "é€\U0001F3A5"), ("s", "nu\0l"), ("l", "5")]
for bundle_flag in (0, 1):
    for p in paths:
        for t, v in values:
            sends.append((bundle_flag, t, p, v.encode()))
# around the 256 byte buffer
for bundle_flag in (0, 1):
    for n in range(200, 260):
        sends.append((bundle_flag, "s", b"/l", b"x" * n))
        sends.append((bundle_flag, "i", b"/" + b"p" * n, b"7"))
        sends.append((bundle_flag, "b", b"/" + b"p" * n, b"1"))
        sends.append((bundle_flag, "d", b"/" + b"p" * n, b"2.5"))
with open(OUT + "sends.txt", "w") as f:
    f.write("# bundle type path-hex value-hex. Fed to OscSender::send by oracle/osc/osc_oracle.cpp.\n")
    for b_, t, p, v in sends:
        f.write(f"{b_} {t} {p.hex() or '-'} {v.hex() or '-'}\n")

# OSC over WebSocket text frames.
texts = [
    '{"path":"/control/abc/play","args":[1]}',
    '{"path":"/control/abc/play","args":[]}',
    '{"path":"","args":[1]}',
    '{"args":[1]}',
    '{"path":5,"args":[1]}',
    '{"path":"/p","args":[true,false,1.5,-0,"s",null,[1],{"a":1}]}',
    '{"path":"/p","args":[null]}',
    '{"path":"/p","args":"1"}',
    '{"path":"/p","args":[1e400]}',
    '{"path":"/p","args":[-1e400]}',
    '{"path":"/p","args":[123456789012345678901234567890]}',
    '{"path":"/p","args":[9007199254740993]}',
    '{"path":"/p","args":[1E2, 1e-2, 0.1]}',
    '{"path":"/a","path":"/b","args":[1]}',
    '{"path":"/a","args":[1],"args":[2,3]}',
    '[{"path":"/a","args":[1]}]',
    '"x"',
    '',
    'not json',
    '{"path":"/a","args":[1]} trailing',
    '{"path":"/a","args":[1]}   \n',
    '  {"path":"/a","args":[1]}',
    '﻿{"path":"/a","args":[1]}',
    '{"path":"/a","args":[1],}',
    '{"path":"/a","args":[1,]}',
    "{'path':'/a','args':[1]}",
    '{"path":"/\\u00e9\\ud83c\\udfa5","args":["\\u0000x"]}',
    '{"path":"/\\ud800","args":[1]}',
    '{"path":"/a","args":[01]}',
    '{"path":"/a","args":[+1]}',
    '{"path":"/a","args":[.5]}',
    '{"path":"/a","args":[NaN]}',
    '{"path":"/a","args":[1.]}',
    '{"path":"/a","args":[-]}',
    '{"path":"/a","args":[1]}\u0000',
    '{"path":"/a\tb","args":[1]}',
    '{"path" : "/a" , "args" : [ 1 ] }',
    '{"path":"/a","args":[' + "[" * 200 + "]" * 200 + ',1]}',
    '{"path":"/a","args":[' + "[" * 2000 + "]" * 2000 + ',1]}',
    '{"path":"/a","args":[TRUE]}',
    '{"path":"/a","args":[1]',
    '{"path":"/a","args":[1e-400,1e-310,4.9e-324,-.5,-0.0,1.0e0,1E+2]}',
    '{"path":"/a","args":[.]}',
    '{"path":"/a","args":[1e]}',
    '{"path":"/a","args":[18446744073709551616,-9223372036854775808,9223372036854775807,9223372036854775808]}',
    '{"path":"/a","args":[-9223372036854775809, 1.5e300, -1.7976931348623157e308, 1.7976931348623159e308]}',
    '{"path":"/a","args":[0.30000000000000004, 123.456e-2, 0e5, 00]}',
    '{"path":"/a","args":[1 2]}',
    '{"path":"/a" "args":[1]}',
    '{"path":"/a",,"args":[1]}',
    '{"path":"/a","args":[1]}}',
    '{"\\u0070ath":"/esc","args":[1]}',
    '{"\\u0070ath":"/esc","path":"/plain","args":[1]}',
    '{"path":"/\\q\\/\\b\\f\\n\\r\\t\\"","args":[1]}',
    '{"path":"/\\u00zz","args":[1]}',
    '{"path":"/\\udfa5\\ud83c","args":[1]}',
    '{"path":"/a","args":[nul]}',
    '{"path":"/a","args":[nulL]}',
    '{"path":"/a","args":[tru]}',
    '{"path":"/a","args":[fals]}',
    '{"path":"/a","args":[false]}',
    '{"path":"/a","args":[{}],"x":{"y":[{"z":null}]}}',
    '{"path":"/a","args":[1],"extra":[1,]}',
    '{}',
    '{"path":"/a","args":[1]}\r\n\t ',
    '{"path":"/a","args":[' + "[" * 1022 + "]" * 1022 + ',1]}',
    '{"path":"/a","args":[' + "[" * 1023 + "]" * 1023 + ',1]}',
    '{"path":"/a","args":[' + "[" * 1024 + "]" * 1024 + ',1]}',
    '{"path":"/a","args":[\'x\']}',
    '{"path":"/\u00e9t\u00e9 \u20ac","args":["\U0001F3A5"]}',
    '{"path":"/n","args":[1e-400]}',
    '{"path":"/n","args":[1e-310]}',
    '{"path":"/n","args":[4.9e-324]}',
    '{"path":"/n","args":[2.5e-324]}',
    '{"path":"/n","args":[2e-308]}',
    '{"path":"/n","args":[2.2250738585072014e-308]}',
    '{"path":"/n","args":[-.5]}',
    '{"path":"/n","args":[-0.0]}',
    '{"path":"/n","args":[1.0e0]}',
    '{"path":"/n","args":[1E+2]}',
    '{"path":"/n","args":[-9223372036854775809]}',
    '{"path":"/n","args":[1.5e300]}',
    '{"path":"/n","args":[-1.7976931348623157e308]}',
    '{"path":"/n","args":[1.7976931348623159e308]}',
    '{"path":"/n","args":[1.7976931348623158e308]}',
    '{"path":"/n","args":[0.30000000000000004]}',
    '{"path":"/n","args":[123.456e-2]}',
    '{"path":"/n","args":[0e5]}',
    '{"path":"/n","args":[0.000]}',
    '{"path":"/n","args":[-]}',
    '{"path":"/n","args":[1-2]}',
    '{"path":"/n","args":[1e5.5]}',
    '{"path":"/n","args":[--1]}',
    '{"path":"/n","args":[1ee5]}',
    '{"path":"/n","args":[0x10]}',
    '{"path":"/n","args":[1_000]}',
    '{"path":"/n","args":[100000000000000000000000000000000000000000000000000000000000]}',
    '{"path":"/n","args":[0.1e-5000]}',
    '{"path":"/n","args":[5e-325]}',
    '\ufeff',
    '\ufeff{}',
    '\ufeff\ufeff{"path":"/a","args":[1]}',
]
with open(OUT + "websocket.txt", "w") as f:
    f.write("# One WebSocket text frame per line, UTF-8 hex. Parsed as OscWebSocketListener does by oracle/osc/osc_oracle.cpp.\n")
    for t in texts:
        f.write((t.encode("utf-8", "surrogatepass").hex() or "-") + "\n")
