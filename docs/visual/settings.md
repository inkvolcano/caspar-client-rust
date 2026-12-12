# Visual parity: Settings and the server, OSC output and Server Config dialogs

Work item 185. The C++ client's own dialogs and the Rust ones, drawn from the
same data and put side by side. Every image in [`settings/`](settings/) has
C++ on the left, Rust on the right, and below them the pixels that differ by
more than 24 per channel (white) over the area both cover.

## How the images are made

```
tests/visual/settings/build.sh /path/to/casparcg-client     # prints the C++ binary
tests/visual/settings/capture.sh <that binary> [out-dir]    # default target/visual/settings
```

- **C++**: `tests/visual/settings/capture.cpp` is built inside a checkout of
  the original against its own libraries (`build.sh` adds it as
  `src/VisualSettings`). It includes `Shell/Main.cpp` with `main` renamed, so
  the database, stylesheets (`loadStyleSheets`) and fonts (`loadFonts`) are
  set up by the original's own code, then starts the managers in `Main.cpp`'s
  order and grabs `SettingsDialog` for every section and every part,
  `DeviceDialog` and `OscOutputDialog` (new and with the first row loaded)
  and `ServerConfigDialog` for the first server, and `PresetDialog`. Needs what the full client
  needs on Linux (see `build.sh`) and the submodules.
- **Rust**: `crates/caspar-ui/examples/visual_settings.rs` starts the real
  `Services` (database, core, settings services) on the same fixture, opens
  Settings as the shell does (`Services::open_settings` / `settings_ui`),
  picks each section and part through `Services::with_settings`, draws the
  child dialogs as `SettingsDialog::child_ui` does and Server Config through
  `ServerConfigWindow`, and saves each window cut out of the screen.
- **Fixture** (one for all views): a database the original makes
  (`VISUAL_INIT_ONLY=1`), with `tests/visual/settings/fixture.sql` on it (two
  servers, one with a server folder; two OSC outputs), and
  `tests/visual/settings/server/casparcg.config` beside an empty
  `casparcg.exe` for Server Config. Each client gets its own copy.
- Both run on one Xvfb screen, theme Flat, font size 12, Open Sans.
- `compare.py` writes the side-by-side images and `report.md`.

The Rust window includes egui's title bar (the C++ grab is the client area
only, the title bar there is the window manager's), so Rust images start
about 30 px lower; the per-pixel figure is mostly that shift and is a guide,
not a gate.

## Fixed in this change

| What a user saw | Fix |
|---|---|
| The Settings window grew a few pixels taller on every frame until it reached the bottom of the screen (the page reserved 24 px for the separator and info line under it, which take more) | `SettingsDialog::ui` reserves what they take; the window opens at the original's 1000x740 (`resize(qMax(width(), 1000), qMax(height(), 740))`) and stays there |
| The Live Stream page and the other notes drew their text twice, once as a label and once in the editor column, which also made the window wider than its page | Notes have no label |
| Group titles were plain text with no line | Bold title (Open Sans Bold, `rgb(200,200,200)`), 12 px before every group but the first, and the original's blue line (`rgba(70,115,195)`) across the page, as `addSection` |
| Labels were left-aligned | Right-aligned against the editors, as `addLabel` |
| The section list had 26 px rows with gaps and was 170 px wide | Rows touch, 17 px, list 190 px wide, as the original's `QListWidget` |
| GPI: twelve inputs, edge before action, action names written `PlayNow`, `Pause/Resume`, `ClearVideoLayer`; GPI Device last | Eight inputs (`comboBoxAction1`-`8`; the database seeds twelve ports, the original shows eight), action then edge, the `.ui` names (`Play Now`, `Pause / Resume`, `Clear Video Layer`, `Clear Channel`), GPI Device first, with group titles and lines |
| Look: the channel colour sliders showed only their handle (the groove was the window's own colour) | 180 px sliders with a grey groove filled blue up to the handle |
| Combo boxes in the pages shrank to their text | At least 135 px |
| Server Config: the form's fields were laid out side by side in one row, so the window ran off the screen and Save / Save and Restart Server / Close were cut off; the tree needed scrolling to see Channel 2 and the last two headings | The form is a column; the tree's rows touch, so a usual config fits |

Item 362 (original pictures in the last dialogs): the Servers and OSC
pages' Add/Remove/Import buttons, the server dialogs' big picture and Test
Connection button and the Save Preset picture are the original PNGs; the
OSC page no longer shows "Add OSC Output" and "Remove OSC Output" as two
stray label rows above the list. All views re-captured.

## Widgets fill their boxes like Qt's (fill sweep)

nick saw the Layout page's panel lists sized to their text inside wider
group boxes. Every Settings page, the Settings child dialogs, the dialogs
harness (`tests/visual/dialogs`) and the main window (`tests/visual/sweep`,
`window`) were then compared widget by widget from the geometry dumps, and
everything Qt stretches now stretches. Before and after pictures:
[fill/](fill/).

| Where | Before | Now (as the C++ client) |
|---|---|---|
| Layout | Lists as wide as their text; column strip as wide as its entries; group boxes as wide as their list | `caspar_common::group_box`: Qt's group box inset (margin 4 + padding 2 + border 1, no frame drawn), the boxes share the row as `qGeomCalc` does (`group_box::shares`), lists fill them, 102 px high; column strip full width; Saved Layouts combo and Panel Sizing combos fill their columns |
| Pages with part tabs | Page 16 px too low | The page starts 22 px under the tab row |
| makePage grids (General, Rundown, Preview, Audio, Look, Panels, Servers) | Spin boxes, combos and fields at their own width | `RowColumns`: column 0 at least 170, columns 1-3 share the rest 8 px apart; spin boxes fill column 1, text settings span columns 1-3, Timezone and Web Server Address span 1-2 |
| Control (OSC, GPI, Live Stream) | Narrow fields | The `.ui` widths (GPI combos/port 131, pulse 81, OSC ports 113, Log Level/Port 120, Quality/Network Cache 81, Parameters 434) |
| Sharing (Sheets, Templates) | Fields at their own width | Group boxes span the page; fields run to its right edge |
| Hotkeys | Key boxes centred and narrow | Two equal columns filling the page, "Press shortcut" placeholder, full-width Restore Defaults |
| Server Config | Tree and form at their content size | Tree and form fill a 4:1 split over Problems / "File as it will be saved" tabs; form fields fill their group |
| Import CasparCG Servers | Tree as tall as its rows | Tree fills the dialog over OK, Name 150 px |
| Server Download | Lists as tall as their rows | Builds and notes share the height 3:2, the install path runs to Choose... |
| Library panel filter row | "Filter the Library" squeezed to 60 px by a 130 px sort combo | Spacing 4 as `filterRow`; the field takes what the device filter (90) and the sort combo (its widest entry) leave |

Left (small): the Panels page's column 1 is 183 px against Qt's 211 (Qt's
column hint from the widest spin box is not modelled); Look's sliders 188
against 244; the Control pages keep egui's grid positions, only the widths
are the `.ui`'s; Hotkeys has no inner scroll frame.

## Accepted differences

These are egui's look, or a different control that does the same job; they
are left as they are.

- **Window chrome**: egui's title bar with "Settings" / the dialog title and
  a close button inside the window. The section name is also shown as a
  heading above the page, beside Reset Section / Cancel / OK (the original
  has Reset Section on the left and no heading).
- **Number boxes** are egui drag values showing the unit inside ("12 pixels",
  "60 seconds") instead of a spin box with arrows and the unit beside it.
- **Check boxes and combo arrows** are egui's.
- **Disabled rows**: the original greys out Interval while "Refresh library
  automatically" is off; the Rust page keeps it enabled (it only matters
  while auto-refresh is on, and the value is kept either way).
- **Servers list**: all fourteen columns are visible, so the list (and
  Import at its right edge) runs across the page; the original's list is
  530 px wide with a scroll bar. The Add, Remove and Import buttons are the
  original's pictures since item 362, as are the OSC output list's.
- **Look**: colour swatches with transparency show egui's checkerboard (the
  original draws the colour over the dialog); there is no "..." button, the
  swatch itself opens the colour picker. Header colours are in one row per
  line with Line / Block / Text written beside them, not as column headings.
- **Server and OSC output dialogs**: a grid of label + field, one per row;
  the original has Port beside Address. The big server picture
  (`ServerBig.png`, drawn at its own 64x64; the C++ label scales it a little
  into two rows) and the picture-only Test Connection button are the
  original's since item 362. Sizes: C++ 472x370 and 450x147, Rust 490x415
  and 340x190.
- **Save Preset** (added in item 362): `Preset.png` left of Name as in the
  original; egui's title bar and the window's minimum width make it 340x123
  against 290x98.
- **Server Config**: the tree has no expand arrows and its headings
  are not bold; there is no splitter handle.

## Values, re-captured after the services merged (item 236)

The first capture ran with the Settings dialog's misc services still on the
recording stand-in. Captured again after PRs #129 (misc services) and #134
(relay service) merged:

- **General > Keep this machine awake** is ticked in both (the original reads
  `KeepAwake` as on unless `false`).
- **Templates > GitHub API** shows the placeholder `https://api.github.com`
  in both (the stored value is empty); the C++ field is narrower, so its
  placeholder is cut off.
- **Live Stream > Try** listed the presets but showed nothing until one was
  picked; a `QComboBox` shows its current item, the first preset ("Default"),
  from the start. **Fixed**: the Rust combo shows the current preset, the first
  when the dialog opens, and keeps the one picked.
- `capture.sh` now parks the pointer in the corner before drawing: it started
  in the middle of the screen, over the Templates page's GitHub API field, so
  the Rust picture had that field's hover frame and tooltip in it.

Other values match; what still differs is listed under Accepted differences
(the Cache folder on Sheets is each program's own folder, so it differs by
design).

## Results (after the fixes)

| View | C++ | Rust | Pixels that differ |
|---|---|---|---|
| [device-edit](settings/device-edit.png) | 472x370 | 490x415 | 14% |
| [device-new](settings/device-new.png) | 472x370 | 490x415 | 15% |
| [osc-output-edit](settings/osc-output-edit.png) | 450x147 | 340x190 | 15% |
| [osc-output-new](settings/osc-output-new.png) | 450x147 | 340x190 | 16% |
| [preset](settings/preset.png) | 290x98 | 340x123 | 12% |
| [server-config](settings/server-config.png) | 1000x760 | 1000x668 | 7% |
| [settings-audio](settings/settings-audio.png) | 1000x740 | 1000x739 | 5% |
| [settings-control-gpi](settings/settings-control-gpi.png) | 1000x740 | 1000x739 | 10% |
| [settings-control-live-stream](settings/settings-control-live-stream.png) | 1000x740 | 1000x739 | 5% |
| [settings-control-osc](settings/settings-control-osc.png) | 1000x740 | 1000x739 | 6% |
| [settings-general](settings/settings-general.png) | 1000x740 | 1000x739 | 6% |
| [settings-hotkeys](settings/settings-hotkeys.png) | 1000x740 | 1000x739 | 11% |
| [settings-look](settings/settings-look.png) | 1000x740 | 1000x739 | 9% |
| [settings-panels-layout](settings/settings-panels-layout.png) | 1000x740 | 1000x739 | 10% |
| [settings-panels-panels](settings/settings-panels-panels.png) | 1000x740 | 1000x739 | 8% |
| [settings-preview](settings/settings-preview.png) | 1000x740 | 1000x739 | 6% |
| [settings-rundown](settings/settings-rundown.png) | 1000x740 | 1000x739 | 8% |
| [settings-servers-server-settings](settings/settings-servers-server-settings.png) | 1000x740 | 1000x739 | 5% |
| [settings-servers-servers](settings/settings-servers-servers.png) | 1000x740 | 1000x739 | 6% |
| [settings-sharing-live-run-sheet](settings/settings-sharing-live-run-sheet.png) | 1000x740 | 1000x739 | 5% |
| [settings-sharing-sheets](settings/settings-sharing-sheets.png) | 1000x740 | 1000x739 | 9% |
| [settings-sharing-templates](settings/settings-sharing-templates.png) | 1000x740 | 1000x739 | 12% |
| [settings-sharing-sheets](settings/settings-sharing-sheets.png) | 1000x740 | 1000x739 | 10% |
| [settings-sharing-templates](settings/settings-sharing-templates.png) | 1000x740 | 1000x739 | 13% |
| [settings-simple-mode](settings/settings-simple-mode.png) | 1000x740 | 1000x739 | 8% |
