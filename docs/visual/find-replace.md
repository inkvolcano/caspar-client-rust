# Visual parity: Find and Replace

![C++ and Rust side by side](find-replace/side.png)

Difference image: [find-replace/diff.png](find-replace/diff.png) (red where the two differ by more than 8%).

## Fixture

A rundown with 'Anna' in labels, template field values (one in a group) and an operator note; the capture types 'anna' and presses Find All.

## Fixed

- Template field values were not searched in the window (4 matches instead of 6): the rows reached caspar-ops without their template fields. Fixed in the shell (see simple-mode.md).
- The window now opens at the C++ size (780 x 520) with the list filling it, instead of shrinking to its contents.
- The list is drawn like the `QTreeWidget`: header, left-aligned cells, the C++ column widths (140, 180, 140, stretch), 17 px rows, framed on the input background. Before, cells were centred in 140 px boxes with no header line.
- Find and Replace with fields span the window and have the clear button (`setClearButtonEnabled`); the scope radios sit on the right after a stretch; the Look in group spans the width in three equal columns.
- A Close button was missing; the buttons are now Show, Find All, Replace All, Close on the right, like the `QDialogButtonBox`.

## Accepted differences

- The Rust dialog is an egui window inside the client with its own title bar; the C++ dialog is a separate system window. This is the same for every dialog in the Rust client.
- Buttons are as wide as their text; the Flat theme makes every C++ push button at least 57 px wide. That is a theme-wide rule for item 188.
- The Look in group has a border; the C++ group box is a filled panel without one.

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build find-replace`. The fixture is
`tests/visual/ops/fixtures/find-replace/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
