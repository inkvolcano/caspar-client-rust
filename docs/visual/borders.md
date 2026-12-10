# Borders and panel frames (C++ vs Rust)

Taken with `tests/visual/window-chrome/capture.py` (same DB, fake server and
smoke rundown for both clients, Xvfb, 1460x950). Each picture shows the C++
client, the Rust client before this change and after it.

- [Flat](borders/Flat-before-after.png), [Flat, top left zoomed](borders/Flat-zoom-top-left.png)
- [Curve](borders/Curve-before-after.png)
- [Light](borders/Light-before-after.png)

What changed:

- No title tab above Audio Levels (its tabs are the channels), the rundown
  column (its own tab row) or Simple Mode (`dock::has_title_tab`, item 224).
  Settings > Appearance header colours for those go to their own tab row.
- Flat: the pane's blue line runs under every title tab, the selected one
  too, and no tab is boxed (`QTabBar::tab` has no border width).
- Server Status, Activity and Trigger Banks pages take `#tabServer,
  #tabActivity, #tabBanks { background-color }` (35 in Flat, against the
  window's 45).
- The rundown's tab row is laid out as `QTabBar` (10 px padding, icon,
  title, close box, the current tab filled, the line under the row) instead
  of egui buttons with boxed close buttons.
- The rundown tree's colour fills the tree under the last row.
- The dock no longer wraps the rundown and Simple Mode in its own scroll
  area, whose bar drew a light line down the rundown column's right edge.

Left for other work: Curve/Light pane boxes and raised tabs (PR #281, which
the rundown tab row should then follow), panels that still draw a second
title row (Trigger Banks, Inspector: PR #272), Library tool box and tree
borders (PR #216), column widths.
