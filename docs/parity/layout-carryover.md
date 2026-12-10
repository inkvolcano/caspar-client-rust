# Layouts carried over between the clients (item 235)

A venue arranges its panels in one client, quits, and starts the other: the
panels must be where they were left, and the same when it goes back. This was
checked **through the windows**, not only through `caspar-settings` or the
layout code: the Rust window driven with pointer events and menu commands,
and the C++ client's own `MainWindow` built from its libraries and driven
through its own widgets (menu actions, a mouse drag on a `PanelResizeHandle`,
Settings > Layout > Saved Layouts).

## What is stored, and what is not

Both clients keep a layout in the `Configuration` table only
(`LayoutPreset::keysFor`): `LayoutColumnOrder`, `LayoutPanel1`-`4`,
`ShowEmptyPanels`, and per panel `PanelSizeMode_`, `PanelCollapsed_`,
`PanelSpan_`, `PanelSpanDir_`, `PanelAnchor_`, `<id>PanelHeight`; Simple
Mode's own (`SimpleLayout*`, `SimpleMode*`) and `SimpleMode` itself.
Named layouts are rows of `LayoutPreset`.

**Window geometry is stored by neither.** The C++ client never saves its
window's size or place (`saveGeometry` appears nowhere): it opens at
`MainWindow.ui`'s size, fitted to the screen it lands on (`constrainToScreen`),
and only Settings > Start in fullscreen survives a restart. The Rust window
does the same (eframe without persistence, `ScreenClamp`); the test
`a_session_that_only_resizes_the_window_stores_nothing` checks that resizing
writes no row and the next start looks the same. Side column widths dragged
in a session are not stored by either (`QSplitter::setSizes(1038/200)` on
every rebuild). Per screen, both fit stored panel heights to the screen's
available height when the layout is built (`fitPanelHeight`), so a layout
made on a tall screen opens shrunk, the same way in each, on a short one.

## The checks

| What | Where | How to run |
|---|---|---|
| Arrange in the Rust window, quit, start again: the same dock, and the rows written as the C++ writes them | `crates/caspar-ui/tests/layout_persistence.rs` | `cargo test -p caspar-ui --test layout_persistence` (~25 s) |
| The same databases opened in the C++ main window and in the Rust window, compared; the C++ window arranging (collapse from the panel menu, a resize-handle drag, a named layout applied in Settings, View > Simple Mode), then the Rust window opening it, then the C++ again | `tools/layout-carryover/` | `tools/layout-carryover/run.sh <casparcg-client checkout>` (builds the C++ libraries the first time, ~25 min on 4 cores; Xvfb, sqlite3, gstreamer1.0-plugins-base/-good) |

The tool compares the **layout**: the columns in order, which panels show,
which column each is in and their order top to bottom. That has to be the
same, or it fails. It also checks that opening a database in either client
changes no layout row, and that the same arrangement made in each client
stores identical rows. Drawn heights are listed but do not fail it (see the
last section).

## Result

Every case gives the same layout in both clients, both ways, and back:

| Case | Arranged in | Opened in the other | Back in the first | Stored rows |
|---|---|---|---|---|
| Untouched (a new database) | Rust | same | | |
| Library collapsed and expanded, Clock collapsed (panel ≡ menus) | Rust and C++ | same | same | identical |
| Preview dragged taller on its separator / resize handle | Rust and C++ | same | same | (heights are the drag's) |
| Four columns, a named layout applied in Settings > Layout | Rust and C++ | same | same | identical |
| View > Simple Mode on | Rust and C++ | same | same | |

The C++ preset apply writes SQL `NULL` for a key the preset leaves out (a
null `QString` bound by `QSqlQuery`), where the Rust client writes `''`. Both
clients read either as empty, so nothing differs on screen; the tool compares
them as equal.

## Fixed on the way

| What an operator saw in the Rust window | Fix |
|---|---|
| A panel dragged taller on its dock separator was back at its old height next start (`PanelResizeHandle` stores `<id>PanelHeight` on release; nothing did here) | `app.rs::store_dragged_heights`: when a drag ends, every panel with a resize handle whose height it changed stores it (at least 80) |
| Collapsing the Library, Clock, Shotbox, Sheets and others from their ≡ menus hid their content but left the dock cell its old size until the next start | `HostedPanels::collapsed_panels`; the dock is rebuilt when one changes, as the C++ panel sets its own fixed height |
| The Shotbox's Collapse was never stored | `caspar-ops` Shotbox panel writes `PanelCollapsed_Shotbox` |
| View > Simple Mode was not stored, so the next start was back in the normal layout | written to the database as the C++ menu action does |
| Expanding a panel wrote `"false"` (Library, Sheets, Clock, Http Log, Performance) where the C++ writes `""` | `""`, as `PanelHelper::setPanelCollapsed` |
| Panels could be dragged into other columns or onto each other's tabs; the C++ has no such thing, and the arrangement was gone at the next start | `draggable_tabs(false)`: the layout is Settings > Layout's |
| A stored height came back about 5% different: the dock was first built for a guessed 900 px and egui_dock takes half a separator off each side of a split | built again for the dock's real height on the first frame, and the separators' share given back to fixed panels |
| Every panel under 175 px was drawn 175 px tall (the Clock's 58 or 93, a collapsed panel's 25, Server Status, Trigger Banks), and the column's other panels moved to make room: egui_dock's `separator.extra` floor, applied every frame | `separator.extra` is 25 px, a collapsed panel's height |
| The Clock was laid out at the registry's default height (58) where the C++ uses its own `expandedHeight` (93 with labels) | `panels::PanelsWith` gives the layout the Clock's height from its settings |

## Heights still drawn differently (not stored values)

These are how the Rust dock draws a layout, not what is stored or read back,
and are left for the visual parity work (docs/visual, items 224 and on):

- **Empty space at the bottom of a column.** The C++ column ends with a
  stretch, so spare height is left empty below the panels. The Rust dock has
  no empty cell and gives it to the panel above the stretch: in the four-column
  case Preview is 769 px tall in Rust and 320 px (its stored height) in C++;
  with Library collapsed the Status Bar takes the column.
- **Panels that size to their content in Qt**: Status Bar 20 px (C++) vs
  50 px (Rust, which also draws a title tab the C++ has not, item 224),
  Trigger Banks 54 vs 111, Server Status 80 vs 122 on a database without
  servers. The Rust dock uses fixed natural heights (`dock::natural_height`).
- Library, Activity and Inspector take what is left, so they differ by the
  sum of the above (about 30-50 px).

## Last run

#### Arranged in Rust (collapsed), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 715 | no |
| StatusBar | 0 | 20 | 50 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 271 | 222 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 270 | 221 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 715 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 271 px, Rust 222 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 270 px, Rust 221 px.

#### Arranged in Rust (dragged), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 250 | 251 | yes |
| StatusBar | 0 | 20 | 514 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 237 | 188 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 236 | 187 | no |

Same layout: the same columns, panels and order. Heights drawn differently: StatusBar: C++ 20 px, Rust 514 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 237 px, Rust 188 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 236 px, Rust 187 px.

#### Arranged in Rust (four-columns), opened in C++

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 769 | no |
| Library | 1 | 896 | 866 | no |
| StatusBar | 1 | 20 | 50 | no |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 920 | yes |
| ServerStatus | 4 | 80 | 120 | no |
| Activity | 4 | 807 | 767 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 769 px; Library: C++ 896 px, Rust 866 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 120 px; Activity: C++ 807 px, Rust 767 px.

#### Arranged in Rust (untouched), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 715 | no |
| StatusBar | 0 | 20 | 50 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 237 | 188 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 236 | 187 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 715 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 237 px, Rust 188 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 236 px, Rust 187 px.

#### Arranged in C++ (collapsed), opened in Rust

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 715 | no |
| StatusBar | 0 | 20 | 50 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 271 | 222 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 270 | 221 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 715 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 271 px, Rust 222 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 270 px, Rust 221 px.

#### ... and opened in C++ again

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 715 | no |
| StatusBar | 0 | 20 | 50 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 271 | 222 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 270 | 221 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 715 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 271 px, Rust 222 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 270 px, Rust 221 px.

Library collapsed and expanded, Clock collapsed: the stored layout rows are identical.

#### Arranged in C++ (dragged), opened in Rust

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 456 | 457 | yes |
| StatusBar | 0 | 20 | 308 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 237 | 188 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 236 | 187 | no |

Same layout: the same columns, panels and order. Heights drawn differently: StatusBar: C++ 20 px, Rust 308 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 237 px, Rust 188 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 236 px, Rust 187 px.

#### ... and opened in C++ again

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 456 | 457 | yes |
| StatusBar | 0 | 20 | 308 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 122 | no |
| Activity | 2 | 237 | 188 | no |
| TriggerBanks | 2 | 54 | 111 | no |
| HttpLog | 2 | 200 | 199 | yes |
| Inspector | 2 | 236 | 187 | no |

Same layout: the same columns, panels and order. Heights drawn differently: StatusBar: C++ 20 px, Rust 308 px; ServerStatus: C++ 80 px, Rust 122 px; Activity: C++ 237 px, Rust 188 px; TriggerBanks: C++ 54 px, Rust 111 px; Inspector: C++ 236 px, Rust 187 px.

#### Arranged in C++ (four-columns), opened in Rust

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 769 | no |
| Library | 1 | 896 | 866 | no |
| StatusBar | 1 | 20 | 50 | no |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 920 | yes |
| ServerStatus | 4 | 80 | 120 | no |
| Activity | 4 | 807 | 767 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 769 px; Library: C++ 896 px, Rust 866 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 120 px; Activity: C++ 807 px, Rust 767 px.

#### ... and opened in C++ again

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 769 | no |
| Library | 1 | 896 | 866 | no |
| StatusBar | 1 | 20 | 50 | no |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 920 | yes |
| ServerStatus | 4 | 80 | 120 | no |
| Activity | 4 | 807 | 767 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 769 px; Library: C++ 896 px, Rust 866 px; StatusBar: C++ 20 px, Rust 50 px; ServerStatus: C++ 80 px, Rust 120 px; Activity: C++ 807 px, Rust 767 px.

The four-column layout applied in Settings: the stored layout rows are identical.

#### Arranged in C++ (simple-mode), opened in Rust

Columns (C++): mainwindow  
Columns (Rust): mainwindow

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| <simple-mode> | 0 | 920 | 920 | yes |

Same layout: the same columns, panels and order.

#### ... and opened in C++ again

Columns (C++): mainwindow  
Columns (Rust): mainwindow

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| <simple-mode> | 0 | 920 | 920 | yes |

Same layout: the same columns, panels and order.

