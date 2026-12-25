# Inspector in the window: C++ vs Rust (item 161)

Re-audit of the Inspector as hosted in the Rust window (after PR #111), against the C++ client
(inkvolcano/casparcg-client at the commit in
`crates/caspar-ui/tests/golden/inspector_window.ORIGINAL_COMMIT`). Every case makes one edit (or a
short run of edits) in the Inspector, saves the rundown and steps undo once, on both sides. The
saved XML and the undo result must be the same bytes.

**Result: all 233 cases match.** Five Rust bugs turned up and are fixed (below). No case needs a
known-differences entry.

## How it is checked

| | C++ (oracle) | Rust (test) |
|---|---|---|
| Where | `oracle/inspector_window/inspector_window_oracle.cpp`, built by `oracle/inspector_window/build.sh <client clone>` against the client's own CMake libraries | `crates/caspar-ui/src/host/inspector_window_tests.rs`, test `every_inspector_edit_saves_what_the_original_saves` |
| Window | real `InspectorWidget` + `RundownTreeWidget` + `InspectorUndo`, Qt offscreen, in-memory SQLite, `DeviceManager`/`GpiManager`/`EventManager` up | `Services::start` (memory DB) + the shell's `HostedPanels` inspector, egui run headless with AccessKit on |
| Data | servers Studio A (127.0.0.1, 2 ch 1080i5000) and Studio B (127.0.0.2, 4 ch 720p5000); library AMB, CG1080I50, GO1080P25 (MOVIE), LOGO (STILL), LOWER-THIRD (TEMPLATE) | the same rows |
| Item | the type's item from `crates/caspar-commands/tests/compat/rundowns/defaults.xml` on Studio A, opened as a rundown, first row selected | the same |
| Finding a field | the row's label (or check box) and the inputs right of it; `Label#n` = the n-th input on the row | the same, from the AccessKit tree; rows tried top to bottom |
| Typing | `QTest::keyClicks`, one key at a time, Return between lines | one `Event::Text` per key per frame, Enter between lines |
| Combo boxes | open the popup, pick the entry, Return | open the list, wheel it until the entry shows, click it |
| Collapsed sections | Simple Mode, Template Settings, Embedded Transform are opened by a click on the header | the same |
| Output | `crates/caspar-ui/tests/golden/inspector_window.golden`: the saved `<item>` (or `unchanged`), then `undo: "<label>" gives back the original` / `leaves ...` | compared case by case; `INSPECTOR_WINDOW_OUT=<dir>` writes the Rust transcript |

The cases are in `oracle/inspector_window/cases.txt` (`TYPE | Section | Label[#n] | action | value`,
`+` lines continue the same case). To regenerate the golden: `oracle/inspector_window/build.sh
<casparcg-client clone>` (needs qt6-base-dev, qt6-multimedia-dev, qt6-websockets-dev,
libvlc-dev, boost and the usual client build deps; see docs on building the C++ client on Linux).
A case the window answers differently on purpose goes in `tests/golden/inspector_window.known`
(case line, preceded by a `# reason` line); the test fails on entries that have become equal again.

The test also fails when any Inspector section grows wider from one frame to the next, or when a
field or button ends up past the panel's right edge (where an operator can't reach it).

## Coverage

All 44 property sections the C++ client builds from its `Inspector*Widget` classes, every field
in their `.ui` files, plus:

- **Metadata**: Label, Notes (a newline is saved as a space in both), Fire at.
- **Output**: Server, Target (combo pick and typed name, for movie, still and template), Channel,
  Video layer, Delay, Duration, Allow GPI, Allow Remote Triggering and its ⇥ id.
- **Target combo boxes**: picking a target renames a label that still follows the target, and
  keeps a label the operator typed (`Kept label` case).
- **Simple Mode** ticks, **Embedded Transform** (Fill with X and W, Opacity with its value,
  Rotation, Anchor, Crop, Clip; on movie, still and template), **Gateway** time condition with its
  minute, **NDI Input**, **Template Settings** newline behaviour.
- **Undo**: every case steps undo once. Single edits give back the original in both; a case with
  several edits undoes the last field only in both (one undo step per field, `Edit <label>`).
- **Duplicate-selection filter**: the 500 ms resend rule is unit-tested in
  `caspar-ui/src/host/inspector.rs` (`the_same_selection_again_within_500_ms_is_not_sent`); the
  window cases open a fresh rundown each time, which goes through the same filter.

Not covered by the window comparison (each has its own unit tests in caspar-panel-inspector):
invoke rows, the template / HTTP GET / HTTP POST data tables and their key/value dialog, sliders
(the spin box next to each one is edited instead), and the Flash layer and Import Values buttons
(they open file dialogs).

## Fixed in this pass

| Where | Bug | Fix |
|---|---|---|
| caspar-panel-inspector `sections.rs` NDI Input | the section's 3-column grid grew wider every frame, pushing the whole Inspector past the panel | 2 columns, "frm" beside the Duration spin, Source box leaves room for its ▾ |
| `output.rs` Target, `sections.rs` Group watch folder | the ▾ list buttons sat past the panel edge and could not be clicked; that widened every header after them | `section::leaving(ui, room, ..)` sizes the box to leave room for the button |
| `output.rs` `set_all` | Allow GPI and Allow Remote Triggering were never saved for a single selected item (the shown item was always skipped; C++ loops all of `allCommands`) | the shown item is skipped only when it was already written |
| `sections.rs` Metadata Fire at | the per-frame note refresh reloaded Fire at from the item, so a time being typed was wiped before Return | reloaded only when the stored value changes (selection, undo) |
| `output.rs` Target | picking a target replaced a label the operator had just typed, because the section compared against the label as it was at selection | the section follows `LabelChanged`, as the C++ widgets share one `LibraryModel` |

## C++ behaviour kept as it is

- Typing a target name renames the label after the first key only (`N` for `NOT-IN-LIBRARY`): the
  label stops matching the previous target text after one key. Rust does the same.
- Template Settings' Newline behaviour defaults to innerHTML.

## Layout differences (no effect on saved data)

- Embedded Transform has its own layout in Rust, and its fields start from their defaults on every
  item (C++ keeps the numbers of the item before, so ticking Fill there saves them). See *Redesigned*
  in `crates/caspar-panel-inspector/DIFFERENCES.md`; the three cases it changes are in
  `inspector_window.known`.
- Editable combo boxes (Target, Source) are a text box with a ▾ list button.
