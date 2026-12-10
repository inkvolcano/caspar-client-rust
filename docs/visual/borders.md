# Borders and panel frames (C++ vs Rust)

Taken with `tests/visual/window-chrome/capture.py` (same DB, fake server and
smoke rundown for both clients, Xvfb, 1460x950). Each picture shows the C++
client, the Rust client before this change and after it. The pictures were
taken while the panels were still laid out by egui_dock; the window now lays
them out itself (`caspar_ui::dock::PanelDock`, EL-10), drawing the same
frames (`dock::FrameStyle`, `PanelFrame`).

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
- The rundown's tab row laid out as `QTabBar` (10 px padding, icon, title,
  close box, the current tab filled, the line under the row) was in the
  pictures; it now lives in PR #422, rebuilt on main's sliding tabs (#417).
- The rundown tree's colour fills the tree under the last row.
- The dock no longer wraps the rundown and Simple Mode in its own scroll
  area, whose bar drew a light line down the rundown column's right edge.
- Curve and Light box each panel (`QTabWidget::pane`: 1 px, 2 px corners)
  and draw its title tab boxed with rounded tops and the sheet's 20 px
  padding (PR #281, `theme::PaneFrame` in `dock::FrameStyle::pane_frame`).
- The Library column's minimum is 200 px, as MainWindow.ui leaves it.

Left for other work: the rundown's Qt tab row (PR #422), which in Curve and
Light should then follow the raised pane tabs; panels that still draw a second title row (Trigger
Banks, Inspector: PR #272); Library tool box and tree borders (PR #216).
