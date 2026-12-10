#!/usr/bin/env python3
"""Write scenes.txt for the window and dock layout sweep (item 376).

    gen_scenes.py > scenes.txt

Every layout below is taken in the three themes at 100 %, and the ones in
SCALED also at 250 %. A layout is the Configuration rows the C++ MainWindow::
rebuildLayout reads (LayoutColumnOrder, LayoutPanel1-4, PanelSizeMode_,
PanelAnchor_, PanelSpan_, PanelCollapsed_, ShowEmptyPanels) plus, for a few,
a window size, keys or a click (see window-chrome/capture.py).
"""

ALL_PANELS = ("AudioLevels,Preview,Library,Duration,StatusBar,Clock,ServerStatus,Activity,"
              "TriggerBanks,Live,NDI,Performance,HttpLog,Sheets,Shotbox,Inspector")

LAYOUTS = [
    ("default", ""),
    ("one-column", "LayoutColumnOrder=mainwindow"),
    ("two-columns", "LayoutColumnOrder=panel1,mainwindow"),
    ("two-columns-right", "LayoutColumnOrder=mainwindow,panel2"),
    ("four-columns", "LayoutColumnOrder=panel1,mainwindow,panel2,panel3 LayoutPanel3=Live,NDI,Performance"),
    ("five-columns", "LayoutColumnOrder=panel1,panel3,mainwindow,panel2,panel4 "
                     "LayoutPanel3=Live,Performance LayoutPanel4=Sheets,Shotbox"),
    ("span-right", "LayoutColumnOrder=panel1,panel3,mainwindow,panel2 LayoutPanel3=Live PanelSpan_Library=1"),
    ("span-left", "LayoutColumnOrder=mainwindow,panel3,panel2 LayoutPanel3=Live "
                  "PanelSpan_Inspector=1 PanelSpanDir_Inspector=left"),
    ("anchors-down", "PanelAnchor_StatusBar=down PanelAnchor_Inspector=down PanelAnchor_Clock=down "
                     "PanelSizeMode_Inspector=fixed PanelSizeMode_Library=fixed"),
    ("size-modes", "PanelSizeMode_Library=fixed PanelSizeMode_Inspector=resizable "
                   "PanelSizeMode_Activity=fixed PanelSizeMode_Preview=expanding"),
    ("collapsed", "PanelCollapsed_Library=true PanelCollapsed_Inspector=true PanelCollapsed_Preview=true"),
    ("empty-panels", "LayoutPanel2= ShowEmptyPanels=true"),
    ("empty-panels-hidden", "LayoutPanel2= ShowEmptyPanels=false"),
    ("all-panels-one-column", "LayoutPanel1=" + ALL_PANELS + " LayoutPanel2="),
    ("listed-twice", "LayoutPanel1=AudioLevels,Inspector,Library LayoutPanel2=Clock,Inspector"),
    ("listed-twice-column-emptied", "LayoutColumnOrder=panel1,mainwindow,panel2,panel3 "
                                    "LayoutPanel3=Live,Clock LayoutPanel2=Live"),
    ("maximised", "size=1920x1080"),
    ("minimum", "size=400x300"),
    ("split-horizontal", "keys=ctrl+backslash"),
    ("split-vertical", "keys=ctrl+shift+backslash"),
    ("status-bar-expanded", "click={statusbar}"),
]

# Where the Status Bar's expand arrow is on the default layout at 1460x950.
STATUS_BAR_ARROW = "189,932"

SCALED = {"default", "four-columns", "collapsed", "split-horizontal", "status-bar-expanded"}

for theme in ("Flat", "Curve", "Light"):
    for name, rows in LAYOUTS:
        rows = rows.replace("{statusbar}", STATUS_BAR_ARROW)
        print(f"{theme}-{name} {theme} {rows}".rstrip())
for theme in ("Flat", "Curve", "Light"):
    for name, rows in LAYOUTS:
        if name in SCALED:
            rows = rows.replace("{statusbar}", STATUS_BAR_ARROW)
            print(f"{theme}-{name}-250 {theme} scale=2.5 {rows}".rstrip())
