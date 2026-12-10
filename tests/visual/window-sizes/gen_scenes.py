#!/usr/bin/env python3
"""Scene lists for the window-size sweep (item 409).

    gen_scenes.py screens            the screens to start, one WxH per line
    gen_scenes.py WxH                the scenes for one screen
    gen_scenes.py min CPP_DIR        the minimum-size scenes, sized from the
                                     C++ logs of the 3840x2160 screen

Each layout is taken on every screen at 100 % and 250 %, the window filling
the screen (logical size = screen / scale, as a maximised window without a
window manager). The minimum scenes put both windows at the size the C++
window says is its minimum (`PROBE topmin` of tools/layout-probe) for that
layout and scale, on a screen big enough for it.
"""
import os
import re
import sys

SCREENS = ["1280x720", "1920x1080", "2560x1440", "3840x2160"]
MIN_SCREEN = "3840x2400"
SCALES = [("100", 1.0), ("250", 2.5)]

ALL_PANELS = ("AudioLevels,Preview,Library,Duration,StatusBar,Clock,ServerStatus,Activity,"
              "TriggerBanks,Live,NDI,Performance,HttpLog,Sheets,Shotbox,Inspector")

LAYOUTS = [
    ("default", ""),
    ("four-columns", "LayoutColumnOrder=panel1,mainwindow,panel2,panel3 LayoutPanel3=Live,NDI,Performance"),
    ("all-panels-one-column", "LayoutPanel1=" + ALL_PANELS + " LayoutPanel2="),
    ("size-modes", "PanelSizeMode_Library=fixed PanelSizeMode_Inspector=resizable "
                   "PanelSizeMode_Activity=fixed PanelSizeMode_Preview=expanding"),
]

THEME = "Flat"


def scenes(screen):
    w, h = (int(v) for v in screen.split("x"))
    for pct, f in SCALES:
        for name, rows in LAYOUTS:
            size = "%dx%d" % (int(w / f), int(h / f))
            yield f"{name}-{screen}-{pct} {THEME} size={size} scale={f} {rows}".rstrip()


def min_scenes(cpp_dir):
    pattern = re.compile(r"PROBE topmin (\d+)x(\d+)")
    for pct, f in SCALES:
        for name, rows in LAYOUTS:
            log = os.path.join(cpp_dir, f"{name}-3840x2160-{pct}.log")
            size = None
            if os.path.exists(log):
                with open(log, encoding="utf-8", errors="replace") as fh:
                    for m in pattern.finditer(fh.read()):
                        size = "%sx%s" % m.groups()
            if size:
                yield f"{name}-min-{pct} {THEME} size={size} scale={f} {rows}".rstrip()


def main():
    arg = sys.argv[1]
    if arg == "screens":
        print("\n".join(SCREENS))
    elif arg == "min":
        print("\n".join(min_scenes(sys.argv[2])))
    else:
        print("\n".join(scenes(arg)))


if __name__ == "__main__":
    main()
