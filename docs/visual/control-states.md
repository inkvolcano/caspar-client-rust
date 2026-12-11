# Hover, pressed, disabled and checked states (item 410)

Every kind of control, in each of its states and in the three themes, as the
original's style sheets make Qt 6.4 draw it, and how the Rust client gets
the same colours.

## How it is checked

- `oracle/control_states/build.sh <casparcg-client> docs/visual/control-states/qt` loads the client's fonts,
  its images (`Widgets.qrc`) and `<Theme>/{Default,Extended,Linux}.css` the
  way `Shell/Main.cpp` does, puts each control in each state with real
  pointer events (QTest: hover, press and hold, release away) and
  `setEnabled`/`setChecked`, grabs it and samples the background (3 px in
  from the left edge, half way down), the border (top edge, half way across)
  and the text (the glyph pixel furthest from the background). Goldens:
  `crates/caspar-ui/tests/golden/control_states/<Theme>.golden`; pictures,
  one strip per kind with the states left to right in golden order:
  [`control-states/qt/`](control-states/qt/).
- `caspar_ui::theme::states::look(sheet, kind, state)` reads a kind's
  background, top border and text in a state with Qt's own cascade
  (`Stylesheet::resolve`: every simple selector whose type is the class or a
  base class, whose sub-control and pseudo-states hold; the most specific
  wins, a later rule among equals; a sub-control without a `color` takes its
  widget's). `tests/control_states.rs` checks it against every sample
  (background and border within 3, text within 28 for anti-aliasing).
- What paints from it, each with a test that it does:
  - egui's own widgets: `Palette::visuals` takes `inactive`/`hovered`/
    `active` from the push button's normal/hover/pressed looks (Curve and
    Light lighten the gradient under the mouse; Flat turns the border blue)
    and sets egui's disabled fade so text on the window is exactly
    `QWidget:disabled { color }` (`states::tests::egui_visuals_are_the_push_button_states`).
  - `caspar_widgets` (push buttons, check boxes, combo and spin boxes):
    `theme/controls.rs` builds every state fill from the cascade
    (`controls::tests::every_state_is_the_cascades`), and the controls take
    egui's disabled fade off and paint Qt's disabled look exactly: same
    border, transparent fill where the sheet says so, grey text.

## Qt facts the oracle showed

- `QTabBar::tab:!selected { color }` (Flat 190) is more specific than
  `QWidget:disabled { color }`, so a disabled unselected tab keeps 190; a
  disabled selected tab is 128.
- A menu bar title under the mouse is `:selected`, enabled or not: Qt
  highlights a disabled title too (Flat 35 fill, Curve 60, Light
  200,220,255) and keeps its grey text.
- Qt never highlights a disabled `QMenu` entry.
- `:pressed` holds `:hover` too (the pointer is on it): Flat's pressed push
  button, tool button, indicator and slider handle have the blue hover
  border; Curve and Light paint the same gradient for hover and pressed.
- Curve's `QSpinBox` has no `:disabled` rule, so a disabled spin box keeps
  its 55 fill (only its buttons go transparent). The Rust spin box made it
  transparent; fixed here.
- `QToolBox::tab:first` has no top border; tabs and tool box tabs take
  `:first`/`:middle`/`:last` from their place.
- A later `::name` in a selector is one more pseudo-state, as Qt's parser
  reads it (`::indicator::unchecked` = `::indicator:unchecked`); the one in
  Flat and Curve sits inside a comment, so no sheet uses it.
- Links are Qt's default link blue (0,0,255) on every theme; the Rust
  client keeps its readable link colour (difference
  `ui/links-read-every-theme`).
- The C++ CMake builds never load Light's sheets (known issue 51), so the
  Light pictures here are what the sheets say, as the qmake builds and the
  Rust client draw them.

## What is left to other open work

These painters are being rewritten by open PRs; they should read their
state colours from `theme::states::look` once both are in:

| Control | Rust painter | Differs from the table below | Owner |
|---|---|---|---|
| Side panel tabs (Live, Preview, Levels, NDI) | `caspar_common::panel_tabs` | Curve/Light: no unselected/hover gradient | #386 (item 379, boxed tabs) |
| Library tool box tabs | `caspar-panel-library` `view.rs` | Curve/Light hover gradient | #386 |
| Menu entries, menu bar titles | `theme/menu_chrome.rs`, `caspar_common::menu` | disabled entries are faded (egui), not 128/160; disabled title not highlighted | #366 (item 382) |
| Header sections | `caspar_common::qt_table` | Curve/Light hover/pressed gradient | #388 (item 398) |
| Dock tabs | `caspar_ui::dock` | hover text/gradient as `QTabBar::tab` | #373 (EL-10) |
| Scroll bars, tooltips, list/tree rows | `caspar_common::qt_chrome` | (item 385, done there) | #369 |

## The samples

Background / top border / text, one number where R = G = B. States are the
oracle's names: `checked_hover` is checked with the mouse on it,
`disabled_hover` disabled with the mouse on it.

| Kind.state | Flat | Curve | Light |
|---|---|---|---|
| `push_button.normal` | 35 / 65 / 246 | 70 / 42 / 251 | 238 / 190 / 39 |
| `push_button.hover` | 35 / 70,115,195 / 246 | 75 / 42 / 251 | 228 / 190 / 38 |
| `push_button.pressed` | 35 / 70,115,195 / 246 | 75 / 42 / 251 | 228 / 190 / 38 |
| `push_button.checked` | 35 / 65 / 246 | 70 / 42 / 251 | 238 / 190 / 39 |
| `push_button.checked_hover` | 35 / 70,115,195 / 246 | 75 / 42 / 251 | 228 / 190 / 38 |
| `push_button.disabled` | 45 / 65 / 124 | 64 / 42 / 127 | 240 / 190 / 162 |
| `push_button.disabled_hover` | 45 / 65 / 124 | 64 / 42 / 127 | 240 / 190 / 162 |
| `tool_button.normal` | 35 / 65 / 237 | 70 / 42 / 240 | 237 / 190 / 51 |
| `tool_button.hover` | 35 / 70,115,195 / 237 | 74 / 42 / 241 | 227 / 190 / 50 |
| `tool_button.pressed` | 35 / 70,115,195 / 237 | 74 / 42 / 241 | 227 / 190 / 50 |
| `tool_button.checked` | 35 / 65 / 237 | 70 / 42 / 240 | 237 / 190 / 51 |
| `tool_button.checked_hover` | 35 / 70,115,195 / 237 | 74 / 42 / 241 | 227 / 190 / 50 |
| `tool_button.disabled` | 45 / 65 / 121 | 64 / 42 / 122 | 240 / 190 / 167 |
| `tool_button.disabled_hover` | 45 / 65 / 121 | 64 / 42 / 122 | 240 / 190 / 167 |
| `combo_box.normal` | 28 / 65 / 239 | 70 / 42 / 242 | 237 / 190 / 49 |
| `combo_box.hover` | 28 / 65 / 239 | 74 / 42 / 242 | 227 / 190 / 48 |
| `combo_box.disabled` | 45 / 65 / 122 | 64 / 42 / 124 | 240 / 190 / 166 |
| `combo_box.disabled_hover` | 45 / 65 / 122 | 64 / 42 / 124 | 240 / 190 / 166 |
| `spin_box.normal` | 28 / 65 / 254 | 55 / 42 / 254 | 255 / 190 / 35 |
| `spin_box.hover` | 28 / 65 / 254 | 55 / 42 / 254 | 255 / 190 / 35 |
| `spin_box.disabled` | 45 / 65 / 127 | 55 / 42 / 127 | 255 / 190 / 160 |
| `spin_box.disabled_hover` | 45 / 65 / 127 | 55 / 42 / 127 | 255 / 190 / 160 |
| `line_edit.normal` | 28 / 65 / 249 | 55 / 42 / 250 | 255 / 190 / 40 |
| `line_edit.hover` | 28 / 65 / 249 | 55 / 42 / 250 | 255 / 190 / 40 |
| `line_edit.disabled` | 45 / 65 / 125 | 64 / 42 / 126 | 240 / 190 / 163 |
| `line_edit.disabled_hover` | 45 / 65 / 125 | 64 / 42 / 126 | 240 / 190 / 163 |
| `check_box.unchecked_normal` | 28 / 65 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `check_box.unchecked_hover` | 28 / 70,115,195 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `check_box.unchecked_pressed` | 28 / 70,115,195 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `check_box.unchecked_disabled` | 45 / 65 / 45 | 64 / 42 / 64 | 240 / 190 / 240 |
| `check_box.checked_normal` | 255 / 65 / 28 | 255 / 42 / 55 | 255 / 190 / 255 |
| `check_box.checked_hover` | 255 / 70,115,195 / 28 | 255 / 42 / 55 | 255 / 190 / 255 |
| `check_box.checked_pressed` | 255 / 70,115,195 / 28 | 255 / 42 / 55 | 255 / 190 / 255 |
| `check_box.checked_disabled` | 255 / 65 / 45 | 255 / 42 / 64 | 255 / 190 / 240 |
| `radio_button.unchecked_normal` | 28 / 65 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `radio_button.unchecked_hover` | 28 / 65 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `radio_button.unchecked_pressed` | 28 / 65 / 28 | 55 / 42 / 55 | 255 / 190 / 255 |
| `radio_button.unchecked_disabled` | 45 / 65 / 45 | 55 / 42 / 55 | 255 / 190 / 255 |
| `radio_button.checked_normal` | 196 / 65 / 65 | 201 / 42 / 84 | 243 / 190 / 183 |
| `radio_button.checked_hover` | 196 / 65 / 65 | 201 / 42 / 84 | 243 / 190 / 183 |
| `radio_button.checked_pressed` | 196 / 65 / 65 | 201 / 42 / 84 | 243 / 190 / 183 |
| `radio_button.checked_disabled` | 199 / 65 / 77 | 201 / 42 / 84 | 243 / 190 / 183 |
| `spin_button.normal` | 28 / 28 / 249 | 69 / 79 / 249 | 237 / 244 / 249 |
| `spin_button.hover` | 28 / 28 / 249 | 73 / 89 / 249 | 227 / 234 / 249 |
| `spin_button.pressed` | 28 / 28 / 249 | 73 / 89 / 249 | 227 / 234 / 249 |
| `spin_button.disabled` | 45 / 45 / 147 | 55 / 55 / 152 | 255 / 255 / 241 |
| `tab.selected` | 70,115,195 / 70,115,195 / 253,253,254 | 75 / 42 / 253 | 228 / 190 / 37 |
| `tab.normal` | 45 / 45 / 185 | 70 / 42 / 249 | 238 / 190 / 40 |
| `tab.hover` | 45 / 45 / 248 | 75 / 42 / 249 | 228 / 190 / 40 |
| `tab.selected_hover` | 70,115,195 / 70,115,195 / 253,253,254 | 75 / 42 / 253 | 228 / 190 / 37 |
| `tab.disabled` | 45 / 45 / 190 | 70 / 42 / 128 | 238 / 190 / 160 |
| `tab.selected_disabled` | 45 / 45 / 127 | 64 / 42 / 127 | 240 / 190 / 161 |
| `toolbox_tab.selected` | 45 / 45 / 248 | 70 / 80 / 248 | 238 / 245 / 41 |
| `toolbox_tab.normal` | 45 / 45 / 189 | 70 / 42 / 253 | 238 / 190 / 37 |
| `toolbox_tab.hover` | 45 / 45 / 253 | 75 / 42 / 253 | 228 / 190 / 37 |
| `toolbox_tab.disabled` | 45 / 45 / 179 | 70 / 42 / 123 | 238 / 190 / 166 |
| `toolbox_tab.selected_disabled` | 45 / 45 / 125 | 55 / 55 / 125 | 255 / 255 / 163 |
| `menu_item.normal` | 35 / 35 / 186 | 60 / 60 / 250 | 248 / 248 / 40 |
| `menu_item.selected` | 44,55,75 / 44,55,75 / 249,250,250 | 80 / 80 / 250 | 200,220,255 / 200,220,255 / 38,39,40 |
| `menu_item.checked` | 35 / 35 / 255 | 60 / 60 / 255 | 248 / 248 / 38 |
| `menu_item.checked_selected` | 44,55,75 / 44,55,75 / 255 | 80 / 80 / 255 | 200,220,255 / 200,220,255 / 37,37,38 |
| `menu_item.disabled` | 35 / 35 / 125 | 60 / 60 / 126 | 248 / 248 / 163 |
| `menu_item.disabled_selected` | 35 / 35 / 125 | 60 / 60 / 126 | 248 / 248 / 163 |
| `menubar_item.normal` | 45 / 45 / 181 | 64 / 64 / 243 | 240 / 240 / 47 |
| `menubar_item.hover` | 35 / 35 / 241 | 60 / 60 / 243 | 200,220,255 / 200,220,255 / 45,46,48 |
| `menubar_item.disabled_hover` | 35 / 35 / 128 | 60 / 60 / 128 | 200,220,255 / 200,220,255 / 160 |
| `menubar_item.disabled` | 45 / 45 / 128 | 64 / 64 / 128 | 240 / 240 / 160 |
| `header_section.normal` | 35 / 35 / 249 | 70 / 80 / 250 | 238 / 245 / 39 |
| `header_section.hover` | 35 / 35 / 249 | 75 / 89 / 250 | 228 / 235 / 39 |
| `header_section.pressed` | 35 / 35 / 249 | 75 / 89 / 250 | 228 / 235 / 39 |
| `header_section.disabled` | 45 / 45 / 125 | 64 / 64 / 126 | 240 / 240 / 163 |
| `slider_handle.normal` | 45 / 65 / 45 | 77 / 42 / 77 | 243 / 190 / 243 |
| `slider_handle.hover` | 45 / 70,115,195 / 45 | 85 / 42 / 85 | 233 / 190 / 233 |
| `slider_handle.pressed` | 45 / 70,115,195 / 45 | 85 / 42 / 85 | 233 / 190 / 233 |
| `slider_handle.disabled` | 45 / 65 / 45 | 64 / 42 / 64 | 240 / 190 / 240 |
| `link.normal` | 45 / 45 / 0,0,255 | 64 / 64 / 0,0,255 | 240 / 240 / 0,0,255 |
| `link.hover` | 45 / 45 / 0,0,255 | 64 / 64 / 0,0,255 | 240 / 240 / 0,0,255 |
| `link.disabled` | 45 / 45 / 0,0,255 | 64 / 64 / 0,0,255 | 240 / 240 / 0,0,255 |
| `label.normal` | 45 / 45 / 253 | 64 / 64 / 253 | 240 / 240 / 37 |
| `label.disabled` | 45 / 45 / 127 | 64 / 64 / 127 | 240 / 240 / 161 |