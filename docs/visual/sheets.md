# Visual parity: Sheets panel

![C++ and Rust side by side](sheets/side.png)

Difference image: [sheets/diff.png](sheets/diff.png) (red where the two differ by more than 8%).

## Fixture

No sheet project: the device has no template path, so the panel shows its 'No project.js found' state. Live sheet data comes from Google's API and is not drawn here; the table and rules are compared in the caspar-sheets differential check (item 176).

## Fixed

- The refresh button showed the word Refresh; the C++ button is the ↻ glyph with 'Refresh sheet data' as its tooltip (and, here, its accessible name).
- The project and tab combo boxes are as narrow as the C++ ones, so the status text has room.
- The data table is a framed box on the input background even before a sheet loads, as the C++ `treeWidgetData` is.

## Accepted differences

- The empty C++ table shows Qt's default header label '1'; the Rust table shows no header until a sheet has columns.
- Shared with every docked panel, left to the window chrome item (188): the
Rust dock tab is followed by a row with the panel's name and its ≡ menu, where
the C++ panel's own tab bar carries the ≡ button in its corner and has no
second title. The C++ tab pane is also a shade darker (35 against 45).

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build sheets`. The fixture is
`tests/visual/ops/fixtures/sheets/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
