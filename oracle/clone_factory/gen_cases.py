#!/usr/bin/env python3
"""Random cases for oracle/clone_factory: new rows of every type, linked
clones made every way the rundown makes them, edits and deletes, over one to
three rundown tabs. The steps are explained at the top of
clone_factory_oracle.cpp.

    gen_cases.py <fields.txt> <cases> <seed>

<fields.txt> is `clone_factory_oracle --fields`: each factory type's new row.
An edit is that row with its values changed at random, kept to the type each
value has (a number stays a number), so reading it never fails.
"""

import random
import sys
import xml.etree.ElementTree as ET

GATEWAYS = {"AUTOPLAYGATEWAY", "FOCUSGATEWAY", "COMMANDGATEWAY"}
STRINGS = ["", "a", "Studio A", "Studio B", "x y", "AMB", "LOWER-THIRD",
           "ü€", "<&>", "%1", " lead", "trail ", "日本", "a\"b'c",
           "f0", "f1", "http://h/p?q=1"]


def read_fields(path):
    fields = {}
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line:
            continue
        name, xml = line.split(" ", 1)
        if xml != "none":
            fields[name] = ET.fromstring(xml)
    return fields


def random_text(rng):
    if rng.random() < 0.7:
        return rng.choice(STRINGS)
    return "".join(rng.choice("abcXYZ019 _-.") for _ in range(rng.randint(1, 8)))


def random_value(rng, default):
    if default in ("true", "false"):
        return rng.choice(["true", "false"])
    try:
        int(default)
        return str(rng.choice([0, 1, 2, 3, 10, 20, -1, 25, 100, rng.randint(-5, 500)]))
    except ValueError:
        pass
    try:
        float(default)
        return rng.choice(["0", "0.5", "1", "1.25", "2", str(round(rng.uniform(-2, 3), 3))])
    except ValueError:
        pass
    return random_text(rng)


def randomised(rng, element, depth=0):
    """A copy of the element with random leaf values. A list element (one
    whose children share a tag, such as templatedata) gets 0-3 entries made
    from its first one, or from a guess when it is empty."""
    copy = ET.Element(element.tag)
    children = list(element)
    if not children:
        copy.text = random_value(rng, element.text or "")
        return copy
    tags = [c.tag for c in children]
    if len(set(tags)) == 1 and len(children) >= 1 and depth > 0:
        for _ in range(rng.randint(0, 3)):
            copy.append(randomised(rng, children[0], depth + 1))
        return copy
    for child in children:
        copy.append(randomised(rng, child, depth + 1))
    return copy


LISTS = {
    # Lists the new rows have empty, with what an entry holds.
    "templatedata": ("componentdata", ["id", "value"]),
    "httpdata": ("httpdata", ["key", "value"]),
}


def edit_xml(rng, fields, item_type):
    row = fields[item_type]
    out = []
    for child in row:
        if child.tag == "clonegroupid":
            continue
        if rng.random() < 0.35:
            # Left out: reading sets the default.
            continue
        if child.tag in LISTS and len(child) == 0:
            entry, keys = LISTS[child.tag]
            element = ET.Element(child.tag)
            for _ in range(rng.randint(0, 3)):
                e = ET.SubElement(element, entry)
                for k in keys:
                    ET.SubElement(e, k).text = random_text(rng)
            out.append(element)
            continue
        out.append(randomised(rng, child))
    return "".join(ET.tostring(e, encoding="unicode") for e in out)


class Case:
    def __init__(self, rng, fields):
        self.rng = rng
        self.fields = fields
        self.types = sorted(fields)
        self.plain = [t for t in self.types if t not in GATEWAYS]
        self.rows = {}  # tab -> estimated row types
        self.tab = None
        self.copied = 0
        self.lines = []

    def step(self, line):
        self.lines.append(line)

    def use_tab(self, n):
        self.tab = n
        self.rows.setdefault(n, [])
        self.step(f"tab {n}")

    def new(self):
        rng = self.rng
        t = rng.choice(self.types) if rng.random() < 0.12 else rng.choice(self.plain)
        device = rng.choice(["Studio A", "Studio B", ""])
        label = random_text(rng)
        name = random_text(rng)
        timecode = rng.choice(["", "00:00:10:00", "01:02:03:04", "x"])
        self.step(f"new {t}\t{device}\t{label}\t{name}\t{timecode}")
        self.rows[self.tab].append(t)
        if t in GATEWAYS:
            self.rows[self.tab].append(t)

    def some_rows(self, most):
        n = len(self.rows[self.tab])
        if n == 0:
            return []
        k = self.rng.randint(1, min(most, n))
        return sorted(self.rng.sample(range(n), k))

    def select(self, most=1):
        rows = self.some_rows(most)
        if rows:
            self.step("select " + " ".join(map(str, rows)))
        return rows

    def run(self):
        rng = self.rng
        tabs = rng.choice([1, 1, 2, 2, 3])
        for n in range(tabs, 0, -1):
            self.use_tab(n)
            for _ in range(rng.randint(1, 4)):
                self.new()
        self.step("pass")
        for _ in range(rng.randint(8, 30)):
            r = rng.random()
            rows = self.rows[self.tab]
            if r < 0.08:
                self.new()
            elif r < 0.12 and tabs > 1:
                self.use_tab(rng.randint(1, tabs))
            elif r < 0.30:
                if self.select(1):
                    self.step("clone")
                    self.rows[self.tab].append("?")
            elif r < 0.36:
                if self.select(1):
                    self.step("unlink")
            elif r < 0.44:
                picked = self.select(3)
                if picked:
                    self.step("copy")
                    self.copied = len(picked)
            elif r < 0.52 and self.copied:
                if rows:
                    self.select(1)
                self.step("pastelinked")
                rows.extend("?" * self.copied)
            elif r < 0.56 and self.copied:
                if rows:
                    self.select(1)
                self.step("paste")
                rows.extend("?" * self.copied)
            elif r < 0.62:
                picked = self.select(2)
                if picked:
                    self.step("delete")
                    del rows[: len(picked)]
            elif r < 0.85:
                if rows:
                    row = rng.randrange(len(rows))
                    t = rows[row]
                    if t == "?" or t not in self.fields:
                        t = rng.choice(self.types)
                    self.step(f"edit {row} {edit_xml(rng, self.fields, t)}")
            else:
                self.step("pass")
        self.step("pass")
        return self.lines


def main():
    fields = read_fields(sys.argv[1])
    count = int(sys.argv[2])
    rng = random.Random(int(sys.argv[3]))
    print("# Generated by oracle/clone_factory/gen_cases.py; see clone_factory_oracle.cpp.")
    for n in range(count):
        print(f"=== case-{n}")
        for line in Case(rng, fields).run():
            print(line)


if __name__ == "__main__":
    main()
