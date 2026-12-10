# Visual parity: Trigger Banks

![C++ and Rust side by side](trigger-banks/side.png)

Difference image: [trigger-banks/diff.png](trigger-banks/diff.png) (red where the two differ by more than 8%).

## Fixture

A rundown with items on banks 1, 2 and 4, and one item on no bank.

## Fixed

- The B1-B9 indicators were egui buttons with a minimum width, so B9 ran off a 320 px panel. They are now nine labels sharing the row, 20 px high, 10 px bold, as in `setupBanksPanel`.
- The bank and channel badges of each row are drawn as styled labels (no border), and rows are 2 px apart with 1 px margins.
- The item label is cut at the channel badge instead of pushing it off the row.

## Accepted differences

- Unlit indicators keep the readable grey chosen for the Light theme in item 121; the C++ grey on grey (100 on 60) is darker.
- Shared with every docked panel, left to the window chrome item (188): the
Rust dock tab is followed by a row with the panel's name and its ≡ menu, where
the C++ panel's own tab bar carries the ≡ button in its corner and has no
second title. The C++ tab pane is also a shade darker (35 against 45).

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build trigger-banks`. The fixture is
`tests/visual/ops/fixtures/trigger-banks/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
