#!/usr/bin/env python3
"""Random operator sessions on spin boxes for spin_oracle (seeded): select
all and type (digits, both separators, signs, spaces, the locale's own
characters), delete, move the cursor, Up/Down, Page Up/Down, Ctrl+Up/Down,
the wheel (whole and half notches, with Ctrl), Enter, focus out and back.

    gen_spin_cases.py fields.txt [seed] [sessions per config] > spin_cases.txt

The configurations are every distinct spin box of the original
(`fields.txt`, written by fields_oracle) plus a few that make the rules
show (groups over 1000, negative ranges, prefixes).
"""
import random
import sys

fields = sys.argv[1] if len(sys.argv) > 1 else None
seed = int(sys.argv[2]) if len(sys.argv) > 2 else 278
per = int(sys.argv[3]) if len(sys.argv) > 3 else 6
rng = random.Random(seed)


def esc(s):
    out = ""
    for c in s:
        if ord(c) < 0x21 or ord(c) >= 0x7F or c in "\\|":
            b = c.encode("utf-16-le")
            for i in range(0, len(b), 2):
                out += "\\u%04x" % int.from_bytes(b[i:i + 2], "little")
        else:
            out += c
    return out


configs = []
if fields:
    for line in open(fields, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        # context | label | config | prefix | suffix | special | value
        p = [x.strip() for x in line.rstrip("\n").split("|")]
        configs.append((p[2], p[3], p[4], p[5], p[6]))
extra = [
    ("int 0 10000 1", "", "", "", "5"),
    ("int -1000 1000 10", "", "", "", "-5"),
    ("int 0 999999 1", "", "", "", "1000"),
    ("int 0 9 1", "#", "", "", "3"),
    ("double -40 -5 0.5 1", "", "\\u0020LUFS", "", "-23"),
    ("double 0 10000 0.5 2", "", "", "", "1234.5"),
    ("double -2 2 0.01 3", "", "", "", "0"),
    ("double -360 360 1 2", "", "", "", "0"),
]
seen = set()
unique = []
for c in configs + extra:
    if c[:4] not in seen:
        seen.add(c[:4])
        unique.append(c)

ALPHABET = list("0123456789") * 3 + list(".,-+ ") + [" ", " ", "٫", "٬", "١", "۵", "'", "’", "−"]


def session():
    ops = []
    focused = True
    for _ in range(rng.randint(3, 14)):
        r = rng.random()
        if not focused:
            ops.append("in")
            focused = True
        if r < 0.35:
            if rng.random() < 0.7:
                ops.append("sel")
            ops.append("t:" + esc("".join(rng.choice(ALPHABET) for _ in range(rng.randint(1, 6)))))
        elif r < 0.45:
            ops.append(rng.choice(["bs", "del", "left", "right", "home", "end"]))
        elif r < 0.65:
            ops.append(rng.choice(["up", "down", "pgup", "pgdn", "cup", "cdown"]))
        elif r < 0.75:
            ops.append(rng.choice(["w:120", "w:-120", "w:60", "w:-60", "cw:120", "cw:-120", "w:240"]))
        elif r < 0.88:
            ops.append("enter")
        else:
            ops.append("out")
            focused = False
    if focused:
        ops.append("out")
    return " ".join(ops)


print("# id | config | prefix | suffix | special | value | ops")
n = 0
for cfg, prefix, suffix, special, value in unique:
    for _ in range(per):
        n += 1
        print("%d | %s | %s | %s | %s | %s | %s" % (n, cfg, prefix, suffix, special, value, session()))
