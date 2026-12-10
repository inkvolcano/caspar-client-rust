# Visual parity: Simple Mode

![C++ and Rust side by side](simple-mode/side.png)

Difference image: [simple-mode/diff.png](simple-mode/diff.png) (red where the two differ by more than 8%).

## Fixture

A rundown with seven Simple Mode keys: a key with an icon and a Next button, a template with two invokes, a double-width heading (separator), two audio keys and a double-width movie, plus one item not shown in Simple Mode.

## Fixed

- The grid was empty for any rundown opened from a file: the shell built caspar-ops' rows without the commands' Simple Mode settings, template fields, invokes and fire-at time. `host::ops::item_data` now reads them from the command and `ShellRundown::commit` writes changes back (moving a key, Replace All in field values), so they are also saved.
- Under the Flat theme the C++ Play / Stop / PVW / Next buttons are 16 px high (the theme's `QPushButton` min and max height overrule `computeControlsHeight`). The panel now takes that height from the theme (`SimpleModePanel::button_height`); Curve keeps the computed height.
- Labels, badges and headings are bold, as their C++ style sheets say; the icon and label sit in the middle of the space the buttons and invoke buttons leave.
- A heading (separator) is filled with the item's colour and bordered like a key, as `applySelectionStyles` does to every cell.

## Accepted differences

- The rundown makes its first row current when it opens, and the Simple Mode grid follows the rundown's current row (`SimpleModeWidget::rundownItemSelected`), so both show the first key selected. Before the follow-up to this item the Rust grid did not follow the rundown.
- The C++ capture shows the empty-grid hint ('No items flagged for Simple Mode yet...') through the keys: the hint label is left visible behind the grid after a refresh while the panel is hidden. Not copied.
- Glyphs on the 16 px buttons are drawn at 14 px; Qt draws them at their computed size and cuts them off.

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build simple-mode`. The fixture is
`tests/visual/ops/fixtures/simple-mode/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
