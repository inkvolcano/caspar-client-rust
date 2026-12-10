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
| A panel dragged taller on its dock separator was back at its old height next start (`PanelResizeHandle` stores `<id>PanelHeight` on release; nothing did here) | `app.rs::store_dragged_heights`: only a press on the separator directly under a panel with a handle starts a drag; on release that panel stores its layout height (not its dock cell, which also holds spare column space) plus the move, `qBound(80, .., column)`, and its column keeps it through window resizes (`dock::ColumnFit::refresh`) |
| Collapsing the Library, Clock, Shotbox, Sheets and others from their ≡ menus hid their content but left the dock cell its old size until the next start (now only that panel's column is laid out again, so column widths moved in the session stay, and only the panel that changed is written, so a layout applied in Settings keeps its other collapsed panels) | `HostedPanels::collapsed_panels`; the dock is rebuilt when one changes, as the C++ panel sets its own fixed height |
| The Shotbox's Collapse was never stored | `caspar-ops` Shotbox panel writes `PanelCollapsed_Shotbox` |
| View > Simple Mode was not stored, so the next start was back in the normal layout | written to the database as the C++ menu action does |
| Expanding a panel wrote `"false"` (Library, Sheets, Clock, Http Log, Performance) where the C++ writes `""` | `""`, as `PanelHelper::setPanelCollapsed` |
| Panels could be dragged into other columns or onto each other's tabs; the C++ has no such thing, and the arrangement was gone at the next start | `draggable_tabs(false)`: the layout is Settings > Layout's |

Stored heights now also come back at the panel's own height in both
clients: the Rust dock sizes side columns like the C++ `QVBoxLayout`
(`dock::ColumnFit`, `dock::Chrome`, merged in #245), and a dragged height is
stored without the dock's tab bar and margins (`Chrome::over`), so the C++
client reads the same number it would have written.

## Heights still drawn differently (not stored values)

These are how the Rust dock draws a layout, not what is stored or read back,
and are left for the visual parity work (docs/visual, items 224 and on). The
heights below are the panel's own (dock cell less its tab bar and margins):

- **Empty space at the bottom of a column.** The C++ column ends with a
  stretch, so spare height is left empty below the panels. The Rust dock has
  no empty cell and gives it to the last panel: in the four-column case
  Preview is 703 px tall in Rust and 320 px (its stored height) in C++.
- Library, Activity and Inspector take what is left after the fixed panels
  and the dock's tab bars, so they are 20-80 px shorter in Rust.
- **A column whose stored heights only just fit.** Every Rust panel has a
  dock tab bar the C++ has not (about 23 px each), so a column the C++ fills
  exactly does not fit in Rust and is shrunk to fit: Preview dragged to
  414 px in the C++ is drawn 380 px in Rust. The stored value is untouched,
  and back in the C++ it is 414 again.

## Last run

Generated by tools/layout-carryover/run.sh on 2026-12-10.

#### Arranged in Rust (collapsed), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 692 | no |
| StatusBar | 0 | 20 | 20 | yes |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 271 | 223 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 270 | 222 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 692 px; Activity: C++ 271 px, Rust 223 px; Inspector: C++ 270 px, Rust 222 px.

#### Arranged in Rust (dragged), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 248 | 248 | yes |
| Library | 0 | 507 | 443 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 237 | 159 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 236 | 218 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 507 px, Rust 443 px; Activity: C++ 237 px, Rust 159 px; Inspector: C++ 236 px, Rust 218 px.

#### Arranged in Rust (four-columns), opened in C++

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 703 | no |
| Library | 1 | 896 | 876 | no |
| StatusBar | 1 | 20 | 20 | yes |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 887 | no |
| ServerStatus | 4 | 80 | 77 | yes |
| Activity | 4 | 807 | 786 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 703 px; Library: C++ 896 px, Rust 876 px; Inspector: C++ 920 px, Rust 887 px; Activity: C++ 807 px, Rust 786 px.

#### Arranged in Rust (untouched), opened in C++

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 692 | no |
| StatusBar | 0 | 20 | 20 | yes |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 237 | 159 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 236 | 218 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 692 px; Activity: C++ 237 px, Rust 159 px; Inspector: C++ 236 px, Rust 218 px.

#### Arranged in C++ (collapsed), opened in Rust

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 692 | no |
| StatusBar | 0 | 20 | 20 | yes |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 271 | 223 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 270 | 222 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 692 px; Activity: C++ 271 px, Rust 223 px; Inspector: C++ 270 px, Rust 222 px.

#### ... and opened in C++ again

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Library | 0 | 745 | 692 | no |
| StatusBar | 0 | 20 | 20 | yes |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 25 | 25 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 271 | 223 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 270 | 222 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Library: C++ 745 px, Rust 692 px; Activity: C++ 271 px, Rust 223 px; Inspector: C++ 270 px, Rust 222 px.

Library collapsed and expanded, Clock collapsed: the stored layout rows are identical.

#### Arranged in C++ (dragged), opened in Rust

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 135 | yes |
| Preview | 0 | 414 | 380 | no |
| Library | 0 | 341 | 323 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 237 | 159 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 236 | 218 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 414 px, Rust 380 px; Library: C++ 341 px, Rust 323 px; Activity: C++ 237 px, Rust 159 px; Inspector: C++ 236 px, Rust 218 px.

#### ... and opened in C++ again

Columns (C++): panel1 | mainwindow | panel2  
Columns (Rust): panel1 | mainwindow | panel2

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 135 | yes |
| Preview | 0 | 414 | 380 | no |
| Library | 0 | 341 | 323 | no |
| <rundown> | 1 | 920 | 920 | yes |
| Clock | 2 | 93 | 93 | yes |
| ServerStatus | 2 | 80 | 78 | yes |
| Activity | 2 | 237 | 159 | no |
| TriggerBanks | 2 | 54 | 54 | yes |
| HttpLog | 2 | 200 | 200 | yes |
| Inspector | 2 | 236 | 218 | no |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 414 px, Rust 380 px; Library: C++ 341 px, Rust 323 px; Activity: C++ 237 px, Rust 159 px; Inspector: C++ 236 px, Rust 218 px.

#### Arranged in C++ (four-columns), opened in Rust

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 703 | no |
| Library | 1 | 896 | 876 | no |
| StatusBar | 1 | 20 | 20 | yes |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 887 | no |
| ServerStatus | 4 | 80 | 77 | yes |
| Activity | 4 | 807 | 786 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 703 px; Library: C++ 896 px, Rust 876 px; Inspector: C++ 920 px, Rust 887 px; Activity: C++ 807 px, Rust 786 px.

#### ... and opened in C++ again

Columns (C++): panel1 | panel2 | mainwindow | panel3 | panel4  
Columns (Rust): panel1 | panel2 | mainwindow | panel3 | panel4

| Panel | Column | C++ height | Rust height | Within 12 px |
|---|---:|---:|---:|---|
| AudioLevels | 0 | 147 | 147 | yes |
| Preview | 0 | 320 | 703 | no |
| Library | 1 | 896 | 876 | no |
| StatusBar | 1 | 20 | 20 | yes |
| <rundown> | 2 | 920 | 920 | yes |
| Inspector | 3 | 920 | 887 | no |
| ServerStatus | 4 | 80 | 77 | yes |
| Activity | 4 | 807 | 786 | no |
| Clock | 4 | 25 | 25 | yes |

Same layout: the same columns, panels and order. Heights drawn differently: Preview: C++ 320 px, Rust 703 px; Library: C++ 896 px, Rust 876 px; Inspector: C++ 920 px, Rust 887 px; Activity: C++ 807 px, Rust 786 px.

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
