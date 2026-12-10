# Visual parity: main window chrome

Work item 188. The C++ client (casparcg-client `073ece65`, the whole application
built with CMake against Qt 6.4) and the Rust client were started on the same
database and data, under Xvfb at 1460x950 (the original form's size), and
photographed scene by scene: the window, each of the eight menus open, three
layout presets and Simple Mode, in Flat, Curve and Light. 33 scenes in all.

Each picture below is C++ on the left, Rust in the middle and the difference on
the right: magenta where a pixel differs by more than 24 in any channel. The
panels' insides are items 181 to 187; this page is about what frames them:
the menu bar, the menus, the panel title tabs, the layout and the status bar.

## How to run it

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client ../casparcg-client
tests/visual/window-chrome/run.sh ../casparcg-client
```

`run.sh` builds both clients (the C++ one as `oracle/smoke/build.sh` does, with
the same packages), starts Xvfb and runs `capture.py` on each, then
`compare.py`. Scenes are lines in `scenes.txt`: a name, a theme, optionally a
menu to open and any `Configuration` rows (a layout preset is just those
rows). `menus.json` holds where each client's menu titles are, for the click
that opens a menu; measure it again if the font or the bar changes. Both
clients get the scripted server of `oracle/smoke` (one channel, two clips, one
template) and the smoke rundown, and the pointer rests on the empty part of the
rundown.

`compare/scores.txt` gives, per scene, the share of pixels that differ in the
whole window and in the menu bar. The whole-window figure is mostly panel
content (other items); the menu bar is now within 4 to 5 % in every theme,
which is anti-aliasing and the clocks' digits.

## What was fixed

| What | C++ | Rust before | Now |
|---|---|---|---|
| Menu bar height | 22 px, Curve and Light with a 1 px line in the last row | 25 px, a grey line under it in every theme | 22 px; the line only where the theme has one (`theme/menu_chrome.rs`) |
| Menu titles | 5 px either side of the text, 6 px between highlights, first at x=6 | 2 px padding, titles bunched up | the same spacing: titles land within 3 px of the C++ ones |
| Title colours | Flat 190 grey, white when open; Light dark text | white in every theme | as the C++ |
| Open title | Flat: 35 grey with a blue line under it; Curve: 60 grey between 42 lines; Light: Fusion's blue (#308cc6) with white text | no highlight | as the C++ (Light: see below) |
| Menus | entries 24 px (Light 25), text 20 px in, 1 px separators (Curve 2 px sunken), menu fill 35 / 60 / white | spaces typed before each label, 12 px of space around separators, egui's dialog colour | the theme's padding, separators, fill and frame; menus are as tall as the C++ ones |
| Checkable entries | Light shows an empty box beside each; Flat and Curve a tick when checked | a "✔" or four spaces before the text | the tick (and Light's box) drawn in the left padding |
| Submenu entries | aligned with the rest | "Mark Item" and "Open Recent Rundown" 12 px further left | aligned |
| Shortcut text | Qt's: `Ctrl+\`, `Ctrl+Shift+\`, `Ins` | egui's: `Ctrl+Backslash`, `Insert` | Qt's text (egui's symbols stay on macOS, as Qt's do there) |
| Panel title tabs, Flat | Clock, Server Status, Activity, Trigger Banks, Library, Live, Inspector, Preview: plain title over the panel (`#tabWidgetClock QTabBar::tab { transparent }`); Http Log, Audio Levels, the rundown: blue | every tab blue | from the theme's sheet per panel (`Theme::panel_tab_fill`); the high-contrast palette keeps every tab marked |
| A panel in two columns | shows once, in the later column (adding a widget again moves it) | shown in both, with egui's red "First use of widget ID" warnings over them | once, in the last column (`dock::plan`) |

Pictures: [Flat window](window-chrome/Flat-window.png),
[Curve window](window-chrome/Curve-window.png),
[Light window](window-chrome/Light-window.png),
[Flat menus](window-chrome/Flat-menus.png),
[Curve menus](window-chrome/Curve-menus.png),
[Light menus](window-chrome/Light-menus.png),
[four-column preset](window-chrome/Flat-preset-four-columns.png),
[four-column preset, Curve](window-chrome/Curve-preset-four-columns.png),
[reordered columns, Library collapsed](window-chrome/Flat-preset-reordered.png),
[Library spanning two columns](window-chrome/Flat-preset-span.png),
[Simple Mode, Flat](window-chrome/Flat-simple-mode.png),
[Simple Mode, Light](window-chrome/Light-simple-mode.png).

![Flat menus](window-chrome/Flat-menus.png)

![Flat window](window-chrome/Flat-window.png)

## Accepted differences

- **Light's open menu title is a darker blue.** Fusion's #308cc6 under white
  text is 3.6:1; it is darkened, keeping its hue, to WCAG AA (4.5:1), as item
  121 does for other text on colour. Listed in `crates/caspar-ui/DIFFERENCES.md`.
- **Light's menus cut off shortcuts in the C++ client** ("Shift" for
  `Shift+C`, "Ctrl+" for `Ctrl+Home`): its menus are too narrow for Fusion's
  wider entries. The Rust menus show the whole shortcut.
- **Menus are 1 px lower and 5 to 10 px narrower**, and Flat's menus have no
  1 px shadow. Not noticeable at a glance.
- **Text is a hair heavier in places** (egui's and Qt's rasterisers); the
  difference images are mostly glyph edges for that reason.
- **The clocks show the time they were taken.**

## Left for other work

These are differences a user would notice that need more than the shell, so
they are listed rather than fixed here.

1. **Every panel's title is shown twice.** The C++ panel *is* a tab widget:
   its tab carries the title and the ≡ menu sits at the right end of the tab
   row (`setCornerWidget`). In the Rust window the dock draws the title tab,
   and then each panel crate draws its own row with the title again and its ≡
   button, about 26 px per panel. The fix needs a small contract between the
   shell and the panel crates: a panel hands the shell its menu (and stops
   drawing its own title row), and the shell draws the ≡ as the tab row's
   corner button. Touches every `caspar-panel-*` crate plus caspar-ops,
   caspar-preview and caspar-sheets, so it is best done in one pass rather
   than by each of items 181 to 187.
2. ~~**Panels whose tabs are their content have an extra title tab.**~~
   Done. Library and Audio Levels (item 418) draw their own tab widget and
   the dock gives them a bare box (`dock::OWN_TAB_WIDGET`); the Appearance
   header colours reach their bars through
   `caspar_common::panel_tabs::with_header`. The rundown column and Simple
   Mode have no title tab either (borders pass, PR #342:
   `dock::has_title_tab`, `PanelFrame::untitled_page`). Live, Preview and NDI
   draw their own bar (`dock::NO_TITLE_TAB`). The Status Bar is a bare row
   (item 229).
3. ~~**Curve and Light frame each panel.**~~ Done (item 225):
   `theme::PaneFrame` reads `QTabWidget::pane` and `QTabBar::tab` from the
   theme's sheet; Curve and Light now box each panel 1 px with 2 px corners
   and draw the title tabs boxed with rounded tops and the sheet's 20 px
   padding either side of the title (`dock::FrameStyle::pane`,
   `PanelFrame::paint_pane`). The tab fill is the gradient's middle colour
   (tabs are filled flat). Flat has no box: its pane border is transparent
   but for the line under the tabs (`FrameStyle::line_under_tab`).
4. ~~**Column widths of extra columns.**~~ Done (item 226): the side
   columns keep their requested 200 px (`200 * n` when spanning, more where
   a column's panels need it, two clocks side by side 271 px) and only the
   main column takes up the rest, as `splitterVertical`'s stretch factors do,
   also when the window is resized (`dock::PanelDock::column_widths`). The Library column
   is 200 px, not 290: MainWindow.ui sets the promoted `widgetLibrary`'s
   200 px minimum after LibraryWidget.ui's own 290 px. Column edges now
   match the C++ pictures within 2 px.
5. **Rundown > Allow Remote Triggering was not ticked after opening a rundown
   that allows it.** Fixed: the tab's player took the rundown's effects first
   and the window dropped this one (`hosted.rs` now hands it back).
6. **Opening a rundown from the command line**: done (item 228). Main
   already matched by the time it was checked: "New Rundown" (made by
   `RundownWidget`'s constructor) and the file's tab beside it, the file's
   in front, as `loadConfiguration` firing `OpenRundownEvent` gives the C++.
   The capture predates the fix. `app::command_line_rundown_tests` keeps it.
7. **The Status Bar panel**: done (item 229). It is now a bare 20 px row at
   the bottom of its column showing only ▴ (and the newest message), with
   no title tab, as `StatusBarWidget` (a fixed-height widget added straight
   to the column). Two things held it open before: egui_dock keeps both
   sides of every split at least `SeparatorStyle::extra` px (175 by default;
   one tab bar since #245's column fit), and the fit only ever grew the leaf.
   `dock::HeightFit` now sizes the Status Bar's leaf exactly, collapsed or
   open. Panel tabs also lost egui_dock's own context menu (Eject), which a
   Qt panel tab never had.
8. **Simple Mode's grid**: done (item 229). The grid's size already
   followed `computeCellSize`; the scroll area now fills the panel as the
   QScrollArea does, so its scroll bar sits at the panel's edge and not
   against the grid. The small grid "over the first cells" in the C++
   picture is the grid's first build, before the panel had its size, still
   painted under the rebuilt one; it is not ported (caspar-ops
   DIFFERENCES.md, `ops/simple-mode-draws-one-grid`). The Simple Mode title
   tab is item 224.

The C++ main window has no toolbars, so there are none to compare.
