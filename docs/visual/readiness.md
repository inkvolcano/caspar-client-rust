# Visual parity: Check Before Going Live

![C++ and Rust side by side](readiness/side.png)

Difference image: [readiness/diff.png](readiness/diff.png) (red where the two differ by more than 8%).

## Fixture

A rundown with an item on a server that is not set up and four on a server that is not connected (no server runs during the capture).

## Fixed

- The window opens at the C++ size (760 x 420) with the list filling it, What and Item sized to their contents and Why stretched, cells left-aligned, a header line.
- Close was missing; Show and Check Again stay on the left and Close is on the right.
- Rust added 'Media and templates were not checked: the missing-media check is off in Settings.' because the shell passed a stub scanner. Since #218 the check runs the real missing-media scan over the client's database, as the C++ `MissingMediaScanner` does (item 233); the line now shows only when the warning is off in Settings. The Rust picture was re-rendered against the same C++ capture.

## Accepted differences

- Dialog title bar and button widths: as for Find and Replace.

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build readiness`. The fixture is
`tests/visual/ops/fixtures/readiness/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
