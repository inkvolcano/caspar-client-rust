# Visual parity: the rundown panel

The C++ client and the Rust client, both running under Xvfb, open the same
rundown and are shot after the same key presses. Item 181.

- Fixture: [`tests/visual/rundown/fixture.xml`](../../tests/visual/rundown/fixture.xml),
  written by `make_fixture.py` from the compatibility corpus's `defaults.xml`
  (which the C++ client wrote): all 45 item types that are not groups, an
  open group with three rows and Auto Play, a closed group on trigger bank 1,
  colours, Auto Play, Loop, Allow GPI and trigger bank 2 on the first row, a
  template with a Duration, a row on a server that does not exist ("Backup"),
  and a hard out of 21:00:00 for the timing bar.
- Shots: `tests/visual/rundown/shoot.sh <C++ binary> [Rust binary]` (C++ built as
  in `oracle/smoke/build.sh`, original at 073ece65; its CMake build leaves the
  Light stylesheets out, known issue 51, so for these shots
  `Stylesheets/Light/{Default,Extended,Windows}.css` were added to
  `Widgets1_resource_files` in `src/Widgets/CMakeLists.txt`). One server,
  "Server", on `oracle/smoke/fake_server.py` (one 1080i5000 channel, so
  25 fps), the clock fixed at 20:00:00 by libfaketime. Every scene is shot in
  each theme (`THEMES`, default Flat, Curve and Light) at 100 % and 250 %
  (`SCALES`: `QT_SCALE_FACTOR` for the C++ client, `WINIT_X11_SCALE_FACTOR`
  for the Rust one). The Rust window is made 186 px wider (`RUST_WINDOW_WIDTH`)
  so that its rundown rows come out about as wide as the C++ ones; the side
  panels around them are item 188's.
- The fixture also holds a looping still with Auto-Loop on, a row whose label
  is far longer than any row, and a clip the server does not have. Each
  client is started twice before the shots, the second time with the server
  in its database, so both have the server's clips in their Library and mark
  the missing one when the rundown opens.
- Scenes (`shoot.py`, run in this order on one window):

| Scene | What it shows |
|---|---|
| opened | the rundown just opened, first row current |
| multi-select | three rows selected with Shift+Down twice |
| group-collapsed / group-expanded | the open group closed with Left, opened with Right |
| active | the group's clip and the Opener played (F2), the Card loaded (F3) |
| frozen | the Opener's OSC time stops moving: FROZEN on its row |
| auto-loop | the looping still played: its Auto-Loop runs |
| disabled | the long-label row disabled with Ctrl+D |
| search | Ctrl+F, "clip", Enter: the search moves to the first match |
| drag | a row dragged three rows down, the drop line showing |
| middle / bottom | Down to the effect rows, then to the end (control rows, gateways, the offline server row, the closed group) |
| closed-group-opened | Right on the closed group, the last row (its rows open below the view) |
| remote-locked | Rundown > Allow Remote Triggering and Lock Rundown: the tab's icon and lock mark |

The difference covers the rows both clients show, 1079 x 820 px (times the
scale) from the tab bar, with a tolerance of 48 per channel so text
anti-aliasing does not count. Most of what is left red is text drawn a pixel
or two apart (Qt and egui place glyphs differently), the gateway rows in
**bottom**, and the badges the C++ client changes later (below).

### Flat

| Scene | 100 % | 250 % | Pixels that differ (100 % / 250 %) |
|---|---|---|---|
| opened | [side by side](rundown/opened-side-by-side.png), [diff](rundown/opened-diff.png) | [side by side](rundown/Flat-2.5/opened-side-by-side.png), [diff](rundown/Flat-2.5/opened-diff.png) | 2.5% / 2.3% |
| multi-select | [side by side](rundown/multi-select-side-by-side.png), [diff](rundown/multi-select-diff.png) | [side by side](rundown/Flat-2.5/multi-select-side-by-side.png), [diff](rundown/Flat-2.5/multi-select-diff.png) | 2.5% / 2.6% |
| group-collapsed | [side by side](rundown/group-collapsed-side-by-side.png), [diff](rundown/group-collapsed-diff.png) | [side by side](rundown/Flat-2.5/group-collapsed-side-by-side.png), [diff](rundown/Flat-2.5/group-collapsed-diff.png) | 2.4% / 2.2% |
| group-expanded | [side by side](rundown/group-expanded-side-by-side.png), [diff](rundown/group-expanded-diff.png) | [side by side](rundown/Flat-2.5/group-expanded-side-by-side.png), [diff](rundown/Flat-2.5/group-expanded-diff.png) | 2.9% / 2.8% |
| active | [side by side](rundown/active-side-by-side.png), [diff](rundown/active-diff.png) | [side by side](rundown/Flat-2.5/active-side-by-side.png), [diff](rundown/Flat-2.5/active-diff.png) | 2.2% / 2.1% |
| frozen | [side by side](rundown/frozen-side-by-side.png), [diff](rundown/frozen-diff.png) | [side by side](rundown/Flat-2.5/frozen-side-by-side.png), [diff](rundown/Flat-2.5/frozen-diff.png) | 2.3% / 2.2% |
| auto-loop | [side by side](rundown/auto-loop-side-by-side.png), [diff](rundown/auto-loop-diff.png) | [side by side](rundown/Flat-2.5/auto-loop-side-by-side.png), [diff](rundown/Flat-2.5/auto-loop-diff.png) | 2.3% / 2.2% |
| disabled | [side by side](rundown/disabled-side-by-side.png), [diff](rundown/disabled-diff.png) | [side by side](rundown/Flat-2.5/disabled-side-by-side.png), [diff](rundown/Flat-2.5/disabled-diff.png) | 1.8% / 1.8% |
| search | [side by side](rundown/search-side-by-side.png), [diff](rundown/search-diff.png) | [side by side](rundown/Flat-2.5/search-side-by-side.png), [diff](rundown/Flat-2.5/search-diff.png) | 1.8% / 1.8% |
| drag | [side by side](rundown/drag-side-by-side.png), [diff](rundown/drag-diff.png) | [side by side](rundown/Flat-2.5/drag-side-by-side.png), [diff](rundown/Flat-2.5/drag-diff.png) | 1.8% / 2.2% |
| middle | [side by side](rundown/middle-side-by-side.png), [diff](rundown/middle-diff.png) | [side by side](rundown/Flat-2.5/middle-side-by-side.png), [diff](rundown/Flat-2.5/middle-diff.png) | 4.1% / 4.6% |
| bottom | [side by side](rundown/bottom-side-by-side.png), [diff](rundown/bottom-diff.png) | [side by side](rundown/Flat-2.5/bottom-side-by-side.png), [diff](rundown/Flat-2.5/bottom-diff.png) | 8.9% / 8.5% |
| closed-group-opened | [side by side](rundown/closed-group-opened-side-by-side.png), [diff](rundown/closed-group-opened-diff.png) | [side by side](rundown/Flat-2.5/closed-group-opened-side-by-side.png), [diff](rundown/Flat-2.5/closed-group-opened-diff.png) | 8.9% / 8.5% |
| remote-locked | [side by side](rundown/remote-locked-side-by-side.png), [diff](rundown/remote-locked-diff.png) | [side by side](rundown/Flat-2.5/remote-locked-side-by-side.png), [diff](rundown/Flat-2.5/remote-locked-diff.png) | 2.3% / 2.1% |

### Curve

| Scene | 100 % | 250 % | Pixels that differ (100 % / 250 %) |
|---|---|---|---|
| opened | [side by side](rundown/Curve-1/opened-side-by-side.png), [diff](rundown/Curve-1/opened-diff.png) | [side by side](rundown/Curve-2.5/opened-side-by-side.png), [diff](rundown/Curve-2.5/opened-diff.png) | 2.3% / 2.0% |
| multi-select | [side by side](rundown/Curve-1/multi-select-side-by-side.png), [diff](rundown/Curve-1/multi-select-diff.png) | [side by side](rundown/Curve-2.5/multi-select-side-by-side.png), [diff](rundown/Curve-2.5/multi-select-diff.png) | 2.3% / 2.0% |
| group-collapsed | [side by side](rundown/Curve-1/group-collapsed-side-by-side.png), [diff](rundown/Curve-1/group-collapsed-diff.png) | [side by side](rundown/Curve-2.5/group-collapsed-side-by-side.png), [diff](rundown/Curve-2.5/group-collapsed-diff.png) | 2.3% / 2.0% |
| group-expanded | [side by side](rundown/Curve-1/group-expanded-side-by-side.png), [diff](rundown/Curve-1/group-expanded-diff.png) | [side by side](rundown/Curve-2.5/group-expanded-side-by-side.png), [diff](rundown/Curve-2.5/group-expanded-diff.png) | 2.9% / 2.7% |
| active | [side by side](rundown/Curve-1/active-side-by-side.png), [diff](rundown/Curve-1/active-diff.png) | [side by side](rundown/Curve-2.5/active-side-by-side.png), [diff](rundown/Curve-2.5/active-diff.png) | 2.0% / 1.7% |
| frozen | [side by side](rundown/Curve-1/frozen-side-by-side.png), [diff](rundown/Curve-1/frozen-diff.png) | [side by side](rundown/Curve-2.5/frozen-side-by-side.png), [diff](rundown/Curve-2.5/frozen-diff.png) | 2.2% / 1.8% |
| auto-loop | [side by side](rundown/Curve-1/auto-loop-side-by-side.png), [diff](rundown/Curve-1/auto-loop-diff.png) | [side by side](rundown/Curve-2.5/auto-loop-side-by-side.png), [diff](rundown/Curve-2.5/auto-loop-diff.png) | 2.2% / 1.8% |
| disabled | [side by side](rundown/Curve-1/disabled-side-by-side.png), [diff](rundown/Curve-1/disabled-diff.png) | [side by side](rundown/Curve-2.5/disabled-side-by-side.png), [diff](rundown/Curve-2.5/disabled-diff.png) | 1.7% / 1.4% |
| search | [side by side](rundown/Curve-1/search-side-by-side.png), [diff](rundown/Curve-1/search-diff.png) | [side by side](rundown/Curve-2.5/search-side-by-side.png), [diff](rundown/Curve-2.5/search-diff.png) | 1.7% / 1.4% |
| drag | [side by side](rundown/Curve-1/drag-side-by-side.png), [diff](rundown/Curve-1/drag-diff.png) | [side by side](rundown/Curve-2.5/drag-side-by-side.png), [diff](rundown/Curve-2.5/drag-diff.png) | 1.7% / 1.9% |
| middle | [side by side](rundown/Curve-1/middle-side-by-side.png), [diff](rundown/Curve-1/middle-diff.png) | [side by side](rundown/Curve-2.5/middle-side-by-side.png), [diff](rundown/Curve-2.5/middle-diff.png) | 3.9% / 4.0% |
| bottom | [side by side](rundown/Curve-1/bottom-side-by-side.png), [diff](rundown/Curve-1/bottom-diff.png) | [side by side](rundown/Curve-2.5/bottom-side-by-side.png), [diff](rundown/Curve-2.5/bottom-diff.png) | 4.7% / 4.5% |
| closed-group-opened | [side by side](rundown/Curve-1/closed-group-opened-side-by-side.png), [diff](rundown/Curve-1/closed-group-opened-diff.png) | [side by side](rundown/Curve-2.5/closed-group-opened-side-by-side.png), [diff](rundown/Curve-2.5/closed-group-opened-diff.png) | 4.7% / 4.5% |
| remote-locked | [side by side](rundown/Curve-1/remote-locked-side-by-side.png), [diff](rundown/Curve-1/remote-locked-diff.png) | [side by side](rundown/Curve-2.5/remote-locked-side-by-side.png), [diff](rundown/Curve-2.5/remote-locked-diff.png) | 2.2% / 1.9% |

### Light

| Scene | 100 % | 250 % | Pixels that differ (100 % / 250 %) |
|---|---|---|---|
| opened | [side by side](rundown/Light-1/opened-side-by-side.png), [diff](rundown/Light-1/opened-diff.png) | [side by side](rundown/Light-2.5/opened-side-by-side.png), [diff](rundown/Light-2.5/opened-diff.png) | 2.4% / 2.1% |
| multi-select | [side by side](rundown/Light-1/multi-select-side-by-side.png), [diff](rundown/Light-1/multi-select-diff.png) | [side by side](rundown/Light-2.5/multi-select-side-by-side.png), [diff](rundown/Light-2.5/multi-select-diff.png) | 2.4% / 2.1% |
| group-collapsed | [side by side](rundown/Light-1/group-collapsed-side-by-side.png), [diff](rundown/Light-1/group-collapsed-diff.png) | [side by side](rundown/Light-2.5/group-collapsed-side-by-side.png), [diff](rundown/Light-2.5/group-collapsed-diff.png) | 2.4% / 2.1% |
| group-expanded | [side by side](rundown/Light-1/group-expanded-side-by-side.png), [diff](rundown/Light-1/group-expanded-diff.png) | [side by side](rundown/Light-2.5/group-expanded-side-by-side.png), [diff](rundown/Light-2.5/group-expanded-diff.png) | 3.0% / 2.8% |
| active | [side by side](rundown/Light-1/active-side-by-side.png), [diff](rundown/Light-1/active-diff.png) | [side by side](rundown/Light-2.5/active-side-by-side.png), [diff](rundown/Light-2.5/active-diff.png) | 2.2% / 1.9% |
| frozen | [side by side](rundown/Light-1/frozen-side-by-side.png), [diff](rundown/Light-1/frozen-diff.png) | [side by side](rundown/Light-2.5/frozen-side-by-side.png), [diff](rundown/Light-2.5/frozen-diff.png) | 2.2% / 2.0% |
| auto-loop | [side by side](rundown/Light-1/auto-loop-side-by-side.png), [diff](rundown/Light-1/auto-loop-diff.png) | [side by side](rundown/Light-2.5/auto-loop-side-by-side.png), [diff](rundown/Light-2.5/auto-loop-diff.png) | 2.2% / 2.0% |
| disabled | [side by side](rundown/Light-1/disabled-side-by-side.png), [diff](rundown/Light-1/disabled-diff.png) | [side by side](rundown/Light-2.5/disabled-side-by-side.png), [diff](rundown/Light-2.5/disabled-diff.png) | 1.7% / 1.6% |
| search | [side by side](rundown/Light-1/search-side-by-side.png), [diff](rundown/Light-1/search-diff.png) | [side by side](rundown/Light-2.5/search-side-by-side.png), [diff](rundown/Light-2.5/search-diff.png) | 1.7% / 1.6% |
| drag | [side by side](rundown/Light-1/drag-side-by-side.png), [diff](rundown/Light-1/drag-diff.png) | [side by side](rundown/Light-2.5/drag-side-by-side.png), [diff](rundown/Light-2.5/drag-diff.png) | 1.8% / 2.1% |
| middle | [side by side](rundown/Light-1/middle-side-by-side.png), [diff](rundown/Light-1/middle-diff.png) | [side by side](rundown/Light-2.5/middle-side-by-side.png), [diff](rundown/Light-2.5/middle-diff.png) | 9.0% / 12.6% |
| bottom | [side by side](rundown/Light-1/bottom-side-by-side.png), [diff](rundown/Light-1/bottom-diff.png) | [side by side](rundown/Light-2.5/bottom-side-by-side.png), [diff](rundown/Light-2.5/bottom-diff.png) | 13.7% / 13.4% |
| closed-group-opened | [side by side](rundown/Light-1/closed-group-opened-side-by-side.png), [diff](rundown/Light-1/closed-group-opened-diff.png) | [side by side](rundown/Light-2.5/closed-group-opened-side-by-side.png), [diff](rundown/Light-2.5/closed-group-opened-diff.png) | 13.7% / 13.4% |
| remote-locked | [side by side](rundown/Light-1/remote-locked-side-by-side.png), [diff](rundown/Light-1/remote-locked-diff.png) | [side by side](rundown/Light-2.5/remote-locked-side-by-side.png), [diff](rundown/Light-2.5/remote-locked-diff.png) | 2.2% / 2.0% |


![The active scene in Flat, C++ left, Rust right](rundown/active-side-by-side.png)

## Fixed

What the first shots showed, and what the Rust panel does now:

| What a user saw | Now |
|---|---|
| Item icons were letters and symbols on a grey square | The original's own images (`assets/icons/`, copied from `src/Widgets/Images`), and the Auto Play, GPI, disconnected and loop icons too |
| The selected row was invisible (the egui theme's blue at 45%, under the row's colour) | The theme's `#treeWidgetRundown::item:selected`: green fill under the row's colour and a 1 px green border; in Curve and Light their own values |
| No green mark on the current row | The current row of the focused pane shows green on its right strip and down the badge's left edge, unless it is playing (`setSelectionHighlight`) |
| Rows did not alternate | Even rows `#treeWidgetRundown` (28), odd rows `alternate-background-color` (45 in Flat); per theme |
| The second line (server, channel, layer, delay, duration) was upright and grey | Italic in Flat and `#labelDevice`'s colour, as each theme sets it |
| Badge text was regular weight | Open Sans ExtraBold (the original asks for `QFont::Black`), bank badges bold |
| The arrow keys did nothing after opening a rundown until the rows were clicked | Opening a rundown (command line, File > Open, Open Recent) gives the tree the keyboard focus, as `openRundown` does; the workspace's own focus requests (pane switches, opening from a URL) now reach the panel too (`take_focus` had no caller) |
| The view did not follow the current row | A new current row is scrolled into view (`scrollTo`) |
| The playing autoplay row kept its own colour | The blue autoplay tint replaces the row's colour, as `setAutoPlayHighlight` does |
| A template's Duration of 125 frames read 2s, the timing bar 0:00 | Rows know their channel's frame rate (the server's channel formats from the database): 5s, and Total 0:05 |
| No disconnected icon on a row whose server is missing or down, nor on a GPI Output row without a GPI box | Shown, and the GPI icons follow the box |
| The separator's badge read "1"; the File Recorder's and the control rows' "1" | "0" on the separator; channel-layer on every other row |
| A group's status icons sat at the top of its row | Centred in the row |
| After the window lost and got back the focus (Alt+Tab), the first Down moved the keyboard to the timing bar's Hard out field and the arrows stopped moving the rows | The tree keeps its arrows whenever it holds the focus (item 377) |
| After Esc (the panic clear's key, a cancelled drag) the arrows did nothing until a click | The tree keeps the focus on Esc, as a QTreeView does |
| No scroll bar; ⤒ ⤓ buttons in the tab bar | The theme's `QScrollBar:vertical` (width, page, handle, borders, radius, minimum length per theme), with the go-to-top and go-to-bottom buttons in its top and bottom ends (`addScrollBarWidget`, 14 x 14); the list ends at the last row as `QTreeWidget` does |
| A long label was elided with "…" | Cut at the row's edge: `labelLabel` is 5,000 px wide in every row widget |
| The loop picture sat at the icon's corner, and only groups showed it | `labelLoopOverlay`: 16 px, centred on the 32 px icon, on every movie and audio row with Loop on |
| A ⚡ glyph for Allow Remote Triggering and a × for closing a tab | The original's `RemoteTriggeringSmall.png` (12 x 13, centred in the 16 px icon box) and `Close.png` / `CloseHover.png` |
| Symbols Open Sans lacks (`⚠`, `🔒`, `🔌`, `🚫`, `⧉`, `⏳`) came from the bundled fonts: outline shapes where Qt drew filled ones | On Linux every one comes from the font Qt's fontconfig fallback takes it from (`fc-match -s "Open Sans"` order, `theme::fonts_with_fallbacks`; checked against Qt for 48 symbols in `crates/caspar-ui/tests/fallback_fonts.rs`, see docs/emoji.md) |
| GPI Output rows had no port on the second line | "🔌 1" in the first free column (item 411), its plug from Unifont Upper as in Qt |
| Gateway exit buttons started under the label and filled the row | At x 62 under the icon, as wide as `rebuildExitButtons` built them (608 when the row is made, the row's width less 70 after the exits or the selection change) |
| Tab titles were always white: unreadable in Light, unselected ones too bright in Flat and Curve | The theme's tab text colours |
| The second Shift+Down did nothing | Shift+arrows extend from the selection's anchor while the current row moves (`QAbstractItemView`'s selection start) |
| The Tools menu had no icons; Open Rundown from URL drew a page outline | Each Tools entry's `*Small.png` (with the original's reuses), `Rundown.png` on the dialog's rows (item 339) |

## Accepted, with a note

- **Window chrome around the panel.** The search bar is the shell's (174,
  188). The comparison starts at the tab bar.
- **Raised tabs in Curve and Light.** The C++ tabs there are boxed, with
  rounded tops and a gradient (`QTabBar::tab` in those sheets); the Rust tab
  row draws them flat as in Flat. The Curve/Light tab and pane frames are
  PR #281's (`PaneFrame`); the rundown's tab row should take them from there
  once it merges.
- **Ctrl+Home and Ctrl+End.** The C++ client adds the first or last row to
  the selection (Qt toggles it, because Ctrl is still held when
  `selectEdgeItem` sets the current row); in these shots the Rust client
  selects only that row. It shows in **group-collapsed**, where the C++
  group row keeps only its green strip. PR #416 (held keys in every
  rundown's selection, item 425) makes the port toggle it as Qt does.
- **FROZEN on rows that share a layer.** The C++ client marks every row on
  the frozen layer (both rows on channel 1, layer 10 in **frozen**); the Rust
  client marks only the row whose file the server names
  (`onair/frozen-clips-follow-item-s-own`, a decided difference). The shots
  send the file name with every time for that reason.
  In the committed pictures the C++ rows show FROZEN only in Light at 100 %:
  the shots held the frozen time for 5 s, and the C++ client, which looks
  once a second after its 3 s, often marked the row after the shot.
  `shoot.py` now holds it for 8 s, and the C++ client then marks it (checked
  in Curve at 250 %).
- **No inline label editing.** Neither client edits a label in the row: the
  label is edited in the Inspector, so there is no scene for it.
- **Channel locks** have no mark on the row in either client (they block the
  commands and show in the status bar; channel-locks e2e).
- **Gateway badge.** The Rust row shows the gateway badge the original sets
  up (`setupGatewayBadge`: "➜0" on the gateway's colour). The C++ client
  shows "1-10" on the channel colour, because the channel signal fired while
  reading the file overwrites it. A C++ fault; not copied.
- **Badges that change later in the C++ client.** A group's badge reads "1"
  after opening and "1-10" once a row has played; the separator's reads "0"
  after opening and "1-10" a little later (compare **opened** and
  **middle**). Both come from `updateChannelBadge` running on later
  signals. The Rust badges keep what the original shows on opening.
- **The NDI input row** shows its icon; the C++ client shows none there.
- **Text placement** differs by a pixel or two: Qt and egui hint and place
  glyphs differently.
- **Rows' frame rates** are read when a rundown is opened, created or
  reloaded. A server's channel format changed in Settings shows on the rows
  at the next of those; the original read it on every paint.
