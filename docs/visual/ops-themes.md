# Visual parity: show-operation panels in every theme and scale (item 391)

Item 187 compared the Shotbox, Trigger Banks, Simple Mode, Sheets, Find and
Replace, Check Before Going Live and Rundown Versions with the C++ client in
Flat at 100 % only (one page each in this folder). Item 391 runs the same
harness in Flat, Curve and Light, at 100 % and 250 %, in more states, and adds
File > Export As-Run Log:

| Fixture | State |
|---|---|
| `shotbox`, `shotbox@empty`, `shotbox@playing` | four rows; none; rows 1 and 3 after Play |
| `trigger-banks`, `trigger-banks@empty` | three banks lit; none |
| `simple-mode`, `simple-mode@empty` | the grid with a missing clip (the error look); nothing flagged |
| `sheets` | no project.js (the only state without Google's servers) |
| `find-replace`, `find-replace@no-match` | six matches; none |
| `readiness`, `readiness@ready` | two problems; nothing to report |
| `rundown-versions`, `rundown-versions@empty` | three versions; none |
| `as-run`, `as-run@empty` | the day picker (three days); the "nothing yet" box |

16 fixtures x 3 themes x 2 scales = 96 pairs. The table of how much differs
is [ops-themes/summary.md](ops-themes/summary.md).

## Running it

```sh
oracle/visual_ops/build.sh /tmp/cpp     # once: the C++ client with the hook
THEMES="Flat Curve Light" SCALES="1 2.5" tests/visual/ops/run.sh /tmp/cpp/build [fixture...]
```

Pictures go to `target/visual/ops/<Theme>@<scale>/<fixture>/{cpp,rust,side,diff}.png`
with `summary.md` beside them (about 20 minutes for all 96 on 4 cores). With
no `THEMES`/`SCALES` it writes `docs/visual/<fixture>/` as item 187 did.

- The theme is the `Theme` setting, written into the fixture's database
  before either client reads it. The scale is `QT_SCALE_FACTOR` for Qt and
  `WINIT_X11_SCALE_FACTOR` for the Rust window, on a 3800 x 2500 Xvfb.
- `patch_client.py` adds the Light style sheets to the scratch C++ checkout's
  CMake resources. The CMake build leaves them out (C++ known issue 54), so
  without this the C++ Light pictures are plain Fusion, not the Light the
  shipped (qmake) build draws.
- `@playing` presses Play on the Shotbox rows listed in the fixture's `play`
  file, in both clients (`CASPAR_VISUAL_PLAY`). Both turn the row green
  whether or not the server is there, so no server is needed.
- The As-Run fixtures point `AsRunFolder` at the fixture; `run.sh` writes the
  day files with today's dates (fixed dates would be pruned after 30 days).

## What scale and theme show

The panels follow the theme and the scale. At 250 % the rows, badges, buttons
and text grow alike in both clients, and the share of differing pixels stays
within about 3 points of the 100 % figure for every fixture. Nothing in these
panels is drawn at 1x and stretched. Light differs
most, mainly because the Light page is bright, so every misplaced edge counts.

![Shotbox, Flat 250 %, playing](ops-themes/Flat-2.5-shotbox-playing.png)
![Shotbox, Light 100 %, playing](ops-themes/Light-1-shotbox-playing.png)

## Fixed here

- **Message boxes no longer darken the window.** `caspar_common::dialog::MessageBox`
  is an egui modal, and egui's modal greys everything behind it. A
  `QMessageBox` is modal but leaves the window as it is, so the backdrop is
  now transparent. This changes every message box in the client, not only
  the As-Run one.
- **As-Run day picker** (`QInputDialog::getItem`): it was 340 px wide with a
  narrow combo box. It is now the C++ 200 px, with the combo box across it.
- **Simple Mode with nothing flagged:** the hint sits under the grid with
  each line centred across the grid, as the C++ grid row with
  `Qt::AlignCenter` does. It was left-aligned.
- **Sheets status line:** it was full-size and bright. It is now the .ui's
  `color: rgba(180, 180, 180, 180); font-size: 10px`, in every theme.

![As-Run, nothing to export](ops-themes/Flat-1-as-run-empty.png)
![As-Run day picker](ops-themes/Flat-1-as-run.png)

## Left to other open work

These differences show in every theme and scale. Each is already the subject
of an open pull request, so this item does not change them too:

- **A second title row** under the dock tab, with ≡ on it (Shotbox, Trigger
  Banks, Sheets). In the C++ client the tab is the only title and ≡ is in the
  tab bar's corner. PR #272 (item 208) moves them, and is why `shotbox@playing`
  shows about 30 % different: every row is about 25 px lower. The Sheets tab says
  "Google Sheets" and the extra row says "Sheets".
- **The tab over Simple Mode**, which makes the Rust grid's cells smaller
  (160 against 170 px in the 900 x 560 fixture). PR #342 removes it
  (`dock::has_title_tab`).
- **Simple Mode's Grid spin boxes and Move button** are egui's in the Rust
  panel and Qt-styled in the C++ one. PR #272 converts them.
- **Scroll bars:** the C++ Simple Mode grid shows its vertical bar (the
  grid is 2 px taller than the view). egui's floating bar shows only on
  hover. PR #369.
- **Dialogs** have an egui title bar inside the picture. The C++ title bar
  belongs to the window manager and is not in the grab (EL-2, PRs #380
  and #381). Dialog buttons are narrower than Qt's minimum widths (PR #381).
- **The Sheets table** has no header before a sheet loads; Qt's
  `QTreeWidget` shows its default "1" header. PRs #369 and #388.

![Simple Mode, Curve](ops-themes/Curve-1-simple-mode.png)
![Sheets, Curve](ops-themes/Curve-1-sheets.png)

## Kept on purpose

- **Unlit B1-B9 labels in Light.** The C++ grey on grey (100 on 60, both at
  200 alpha) cannot be read on the Light page: the labels vanish. The Rust
  labels stay dim but readable (difference `ops/unlit-b1-b9-labels-grey-grey`,
  item 121).

![Trigger Banks, Light](ops-themes/Light-1-trigger-banks.png)

## C++ findings

- **In Light, a ticked check box looks unticked.** `Light/Default.css` draws
  `QCheckBox::indicator` on white and puts `CheckboxChecked.png` on it for
  `:checked`, but that image is a white tick (every pixel 255, 255, 255). So
  Find and Replace's "Item labels", "Template field values" and "Operator
  notes" show as empty boxes in Light, though they are ticked. The Rust
  client shows the ticks. nick chose to keep the visible tick (C++ known
  issue 98, difference `ui/light-check-box-tick-shows`).
- The C++ Simple Mode grab can show an earlier, narrower grid and the "No
  items flagged" hint faintly behind the final one. This comes from the
  harness: it calls `refresh()` and grabs before the old cells' `deleteLater`
  has run. The window does not show it.

![Find and Replace, Light](ops-themes/Light-1-find-replace.png)
