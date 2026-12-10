# Visual parity: Rundown Versions

![C++ and Rust side by side](rundown-versions/side.png)

Difference image: [rundown-versions/diff.png](rundown-versions/diff.png) (red where the two differ by more than 8%).

## Fixture

Show.xml with three versions in 'Show.xml versions' and one file that is not a version.

## Fixed

- The window opens at the C++ size (560 x 380) with the list filling it. Dates were cut off in a 140 px column; Saved and Size now share the width as Qt shares it (Saved is set to stretch and Size is the stretched last section), and sizes are right-aligned.
- Close was missing; it now sits beside Open Folder on the right.

## Accepted differences

- Dialog title bar and button widths: as for Find and Replace.

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build rundown-versions`. The fixture is
`tests/visual/ops/fixtures/rundown-versions/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
