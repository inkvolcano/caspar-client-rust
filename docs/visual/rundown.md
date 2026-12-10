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
  in `oracle/smoke/build.sh`, original at 073ece65). One server, "Server", on
  `oracle/smoke/fake_server.py` (one 1080i5000 channel, so 25 fps), the Flat
  theme, the clock fixed at 20:00:00 by libfaketime. The Rust window is made
  186 px wider so that its rundown rows come out as wide as the C++ ones
  (1099 px); the side panels around them are item 188's.
- Scenes (`shoot.py`): **opened** (first row current), **active** (the group's
  clip and the Opener played with F2, the Card loaded with F3), **middle** and
  **bottom** (Down pressed to the end of the rundown).

| Scene | Side by side (C++ left) | Difference (red: differs) | Pixels that differ |
|---|---|---|---|
| opened | [png](rundown/opened-side-by-side.png) | [png](rundown/opened-diff.png) | 1.9% |
| active | [png](rundown/active-side-by-side.png) | [png](rundown/active-diff.png) | 1.7% |
| middle | [png](rundown/middle-side-by-side.png) | [png](rundown/middle-diff.png) | 4.2% |
| bottom | [png](rundown/bottom-side-by-side.png) | [png](rundown/bottom-diff.png) | 13.9% |

The difference covers the rows both clients show, 1079 x 820 px from the first
row, with a tolerance of 48 per channel so text anti-aliasing does not count.
Most of what is left red is text drawn a pixel or two apart (Qt and egui place
glyphs differently) and the gateway rows in **bottom**.

![The active scene, C++ left, Rust right](rundown/active-side-by-side.png)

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
| The arrow keys did nothing after the first press, and nothing at all after opening a rundown | The tree keeps the keyboard focus (egui dropped the focus of a widget id nothing used each frame, and moved it on arrow keys); opening a rundown gives it the focus, as `openRundown` does |
| Down on an open group jumped over its rows | Up and Down go to the row above or below on screen, into open groups, as `QTreeWidget` does (the rundown's own `selectItemBelow` still steps over groups where the original uses it) |
| The view did not follow the current row | A new current row is scrolled into view (`scrollTo`) |
| No Auto Play arrows | Auto Play is read from the file for movies, stills, templates and groups, and a group's Loop |
| The playing autoplay row kept its own colour | The blue autoplay tint replaces the row's colour, as `setAutoPlayHighlight` does |
| A template's Duration of 125 frames read 2s, the timing bar 0:00 | Rows know their channel's frame rate (the server's channel formats from the database): 5s, and Total 0:05 |
| No disconnected icon on a row whose server is missing or down, nor on a GPI Output row without a GPI box | Shown, and the GPI icons follow the box |
| The separator's badge read "1"; the File Recorder's and the control rows' "1" | "0" on the separator; channel-layer on every other row |
| Gateway rows had no exit buttons | The gateway's settings are read from the file, so its buttons show |
| A group's status icons sat at the top of its row | Centred in the row |

## Accepted, with a note

- **Window chrome around the panel.** The search bar, the tab bar (the C++
  client opens `--rundown` in a second tab beside "New Rundown"; the Rust
  client has one tab) and the go-to-top/bottom buttons are the shell's and
  the tabs item's (174, 188). The panel itself starts at the first row.
- **Gateway badge.** The Rust row shows the gateway badge the original sets
  up (`setupGatewayBadge`: "➜0" on the gateway's colour). The C++ client
  shows "1-10" on the channel colour, because the channel signal fired while
  reading the file overwrites it. A C++ fault; not copied.
- **Badges that change later in the C++ client.** A group's badge reads "1"
  after opening and "1-10" once a row has played; the separator's reads "0"
  after opening and "1-10" a little later (compare **opened** and
  **middle**). Both come from `updateChannelBadge` running on later
  signals. The Rust badges keep what the original shows on opening.
- **Gateway exit buttons** start under the label and fill the row; the C++
  buttons start under the icon (x 62, not moved with the badge) and are as
  wide as the row was when they were built.
- **GPI Output's port** ("⇶ 1" on the second line) and the movie and audio
  Loop overlay are not shown yet: the shell's rundown still runs on
  `BasicCommand`, which carries neither. They come with the real command
  types in the shell (see `crates/caspar-ui/src/rundown_vm.rs`).
- **The NDI input row** shows its icon; the C++ client shows none there.
- **Text placement** differs by a pixel or two: Qt and egui hint and place
  glyphs differently.
- **Rows' frame rates** are read when a rundown is opened, created or
  reloaded. A server's channel format changed in Settings shows on the rows
  at the next of those; the original read it on every paint.
