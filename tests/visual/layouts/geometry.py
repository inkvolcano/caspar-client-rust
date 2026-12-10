#!/usr/bin/env python3
"""Compare where each panel sits in the C++ and the Rust window, per scene.

    geometry.py CPP_DIR RUST_DIR [OUT.md]

CPP_DIR holds the scene logs of a capture.py run with PROBE_LIB set (the
PROBE lines of tools/layout-probe); RUST_DIR the <scene>.probe files the Rust
window wrote (CASPAR_LAYOUT_PROBE, crate::dock::probe_lines). For every panel
of the side columns it prints the C++ and Rust box (x, y, width, height in
logical pixels from the window's top left) and how far the left, top, right
and bottom edges are apart. A Rust leaf is its dock tab bar plus body, a C++
panel its widget, header row included: the same outer box when the two
match. Edges within TOLERANCE px count as matching.
"""
import os
import re
import sys

TOLERANCE = 3

# C++ widget (class or object name) -> panel id.
CPP_NAMES = {
    "AudioLevelsWidget": "AudioLevels", "PreviewWidget": "Preview", "LibraryWidget": "Library",
    "DurationWidget": "Duration", "StatusBarWidget": "StatusBar", "ClockWidget": "Clock",
    "tabWidgetServer": "ServerStatus", "tabWidgetActivity": "Activity", "tabWidgetBanks": "TriggerBanks",
    "LiveWidget": "Live", "NdiPanelWidget": "NDI", "PerformancePanelWidget": "Performance",
    "HttpResponsePanelWidget": "HttpLog", "SheetsPanelWidget": "Sheets", "ShotboxPanelWidget": "Shotbox",
    "InspectorWidget": "Inspector", "SimpleInspectorWidget": "SimpleInspector",
    "splitterHorizontal": "Rundown",
}

LINE = re.compile(r"PROBE\s+(\S+) '([^']*)' at (-?\d+),(-?\d+) (\d+)x(\d+)")
LEAF = re.compile(r"PROBE leaf (\S+) at (-?\d+),(-?\d+) (\d+)x(\d+)")


def cpp_boxes(path):
    boxes = {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = LINE.search(line)
            if not m:
                continue
            cls, name = m.group(1), m.group(2)
            pid = CPP_NAMES.get(name) or CPP_NAMES.get(cls)
            if pid and pid not in boxes:
                boxes[pid] = tuple(int(v) for v in m.groups()[2:])
    return boxes


def rust_boxes(path):
    boxes = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            m = LEAF.search(line)
            if not m:
                continue
            ids = m.group(1).split("+")
            pid = "Rundown" if ids[0] in ("Rundown", "SimpleMode") else ids[0]
            boxes[pid] = tuple(int(float(v)) for v in m.groups()[1:])
    return boxes


def main():
    cpp_dir, rust_dir = sys.argv[1], sys.argv[2]
    out = open(sys.argv[3], "w", encoding="utf-8") if len(sys.argv) > 3 else sys.stdout
    total = matched = 0
    for name in sorted(os.listdir(rust_dir)):
        if not name.endswith(".probe"):
            continue
        scene = name[:-6]
        log = os.path.join(cpp_dir, scene + ".log")
        if not os.path.exists(log):
            continue
        cpp, rust = cpp_boxes(log), rust_boxes(os.path.join(rust_dir, name))
        if not cpp:
            continue
        print("\n### %s\n" % scene, file=out)
        print("| panel | C++ x,y wxh | Rust x,y wxh | left | top | right | bottom |", file=out)
        print("|---|---|---|---|---|---|---|", file=out)
        for pid in sorted(set(cpp) | set(rust), key=lambda p: (cpp.get(p, rust.get(p))[0], cpp.get(p, rust.get(p))[1])):
            a, b = cpp.get(pid), rust.get(pid)
            fmt = lambda r: "%d,%d %dx%d" % r if r else "-"
            if a and b:
                d = (b[0] - a[0], b[1] - a[1], (b[0] + b[2]) - (a[0] + a[2]), (b[1] + b[3]) - (a[1] + a[3]))
                cells = ["%+d" % v if abs(v) > TOLERANCE else "ok" for v in d]
                total += 1
                matched += all(abs(v) <= TOLERANCE for v in d)
            else:
                cells = ["missing"] * 4
                total += 1
            print("| %s | %s | %s | %s |" % (pid, fmt(a), fmt(b), " | ".join(cells)), file=out)
    print("\n%d of %d panel boxes match within %d px" % (matched, total, TOLERANCE), file=out)


if __name__ == "__main__":
    main()
