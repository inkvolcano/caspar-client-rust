# Visual parity: scroll bars, tooltips, item-view rows and focus

Work item 385. The C++ client never draws these itself: its style sheets
(`Stylesheets/<Theme>/{Default,Extended,<platform>}.css`) and Qt's base style
(Fusion on Linux, `windowsvista` on Windows) do. egui drew all four its own
way. They are now drawn by `caspar_common::qt_chrome`, which every panel and
dialog uses:

| What | C++ (Qt) | Rust before | Rust now |
| --- | --- | --- | --- |
| Scroll bars | the theme's `QScrollBar` rules: 12 px gradient bar with a 6 px rounded handle (Curve, Light), 16 px flat bar with a 4 px inset handle (Flat); no hover or pressed look | egui's: thin, brighter under the pointer, no arrows | the same rules rasterised pixel for pixel (`QtScrollArea::show_qt`) |
| Scroll bar clicks | a page per click, repeating after 500 ms every 50 ms; the hidden arrows (first and last 12 or 17 px) step 20 px; middle click centres the handle; a drag maps through the groove, so the handle runs ahead of the pointer; right click: Qt's scroll menu | jump to the click, drag 1:1 | as Qt |
| Tooltips | `QTipLabel`: pale yellow, black text, 1 px black frame, 3 px margins, the theme's `QToolTip` font size (11 px; 12 px in Curve on Linux and Mac), never wrapped; at the pointer + (2, cursor height); after 700 ms still, at once within 2 s; hidden after 10 s (+40 ms a character past 100), on click, key, wheel or leaving the widget; also on disabled widgets | egui's window-coloured popup under the widget, 0.5 s, wrapped at 500 px, enabled widgets only | as Qt (`QtTip::qt_tip`, `qt_tip_ui` for pictures) |
| Item-view rows | no hover fill in trees and tables (`::item:hover` is transparent), Fusion's hover panel in plain lists, the selection fill edge to edge, Fusion's focus panel on the current row when it is not selected | egui's hover fill on every row | `qt_chrome::item_row` and `RowLook` (the panels that paint their own rows already used the theme's selection; see below) |
| Keyboard focus | nothing on buttons, check boxes, combo boxes, tool buttons; a line edit shows its selected text | egui's pressed look | unchanged: see *Left* |

## How it is checked

* **Oracle.** [`oracle/qt_chrome`](../../oracle/qt_chrome/) builds
  `chrome_oracle.cpp` against Qt 6 (offscreen, no client build): it loads the
  client's fonts and Linux sheets as `Shell/Main.cpp` does and prints, per
  theme, the scroll bar's subcontrol rectangles for nine range/page/value
  cases, rows of pixels across and along a bar, what clicks and a held button
  do, the tip label's font, size, margins, colours and place, item-view
  colours (hover, selection, focus panel), and whether focus changes each
  control. `build.sh <casparcg-client>` writes the goldens to
  `crates/caspar-ui/tests/golden/qt_chrome/` and Qt's pictures.
* **Test.** `crates/caspar-ui/tests/qt_chrome.rs` holds the port to every
  number: handle positions and lengths exactly, the pixels across the handle
  and a page within 1 level, along the bar all but the antialiased handle
  ends, the click results, tooltip size (height exact, width within 1 px)
  and placement including the screen-edge flips, and the row colours.
* **Pictures.** `cargo run -p caspar-ui --example qt_chrome_gallery -- <Theme> <png>`
  (under Xvfb) draws the same bars and tips in the real window;
  `oracle/qt_chrome/compare.py` puts Qt's (left) and Rust's (right) side by
  side at 4x in [qt-chrome/](qt-chrome/):

| Theme | Vertical bar | Horizontal bar | Tooltip | Two-line tooltip |
| --- | --- | --- | --- | --- |
| Curve | [0.0 %](qt-chrome/Curve-scroll-v.png) | [0.1 %](qt-chrome/Curve-scroll-h.png) | [18.5 %](qt-chrome/Curve-tooltip-1.png) | [13.8 %](qt-chrome/Curve-tooltip-2.png) |
| Flat | [0.0 %](qt-chrome/Flat-scroll-v.png) | [0.0 %](qt-chrome/Flat-scroll-h.png) | [17.5 %](qt-chrome/Flat-tooltip-1.png) | [14.3 %](qt-chrome/Flat-tooltip-2.png) |
| Light | [1.0 %](qt-chrome/Light-scroll-v.png) | [1.0 %](qt-chrome/Light-scroll-h.png) | [17.5 %](qt-chrome/Light-tooltip-1.png) | [14.3 %](qt-chrome/Light-tooltip-2.png) |

The percentage is the share of pixels more than 8 levels apart. The bars'
remainder is the rounded handle's antialiasing (Qt's exact-area coverage
against a 4 x 4 sample grid). The tooltips' frame, fill, margins and line
positions match; what differs is glyph antialiasing and egui's fractional
advances inside the text (see `docs/visual/text.md`), which also puts the
width within a pixel of Qt's.

## Measured facts worth knowing

* The handle is laid out over the bar's **whole** length although the
  hidden arrow buttons still take their 12 px (Flat: 17 px) at each end:
  clicks there step a line, before the handle is tried. A drag or middle
  click maps the pointer through the groove between the arrows, so the
  handle moves faster than the pointer (Curve: 134/110).
* `QWidget { font-size: 12px }`, appended last by `Main.cpp`, does **not**
  win over `QToolTip { font-size: 11px }` for the tip label.
* `QAbstractItemView { outline: 0px }` does not stop Fusion's focus panel on
  the current item of a focused view; it shows when that row is not selected.
* `QToolTip::palette()` is the platform's: Fusion's #ffffdc on Linux; on
  Windows `COLOR_INFOBK` (#ffffe1 by default), read from `qwindowstheme.cpp`
  (Qt 6.5.3, the Windows build's), not measured. The tip opens at the pointer
  plus (2, the cursor's height): 32 px on Windows, `XCURSOR_SIZE` (24) on X11.

## Left

* **Focus on buttons, check boxes and combo boxes.** egui draws the widget
  with keyboard focus in its pressed (`active`) style and gives no hook to
  draw it otherwise; Qt draws no focus mark at all. The Qt-style controls of
  PR #272 (`caspar_widgets`) can drop it once they replace `ui.button` and
  `ui.checkbox`; until then this stays (`common/qt-chrome-focus-pressed-look`).
* **Rows painted by panels.** `item_row` is the shared Qt row; the rundown,
  Library and Inspector trees paint their own rows (already with the
  theme's selection and no hover fill). Lists built from `selectable_label`
  (Settings pages, dialogs) still show egui's hover fill until they move to
  `item_row`.
* **Rich-text tooltips** (`<img>` thumbnails) use Qt's frame and placement
  (`qt_tip_ui`) but not `QLabel`'s word-wrap width heuristic.
* **Wheel speed** is item 388.
