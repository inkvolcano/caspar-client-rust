# Visual parity: Shotbox

![C++ and Rust side by side](shotbox/side.png)

Difference image: [shotbox/diff.png](shotbox/diff.png) (red where the two differ by more than 8%).

## Fixture

Four rows from the `ShotboxItems` setting: a movie, a still, a template and an unlabelled audio item.

## Fixed

- Play, Stop and Next took egui's square 30 x 24 buttons. Under the Flat theme the C++ buttons are 57 x 16, because the theme's `QPushButton { min-width: 55px; max-height: 14px }` overrules `setFixedSize(30, 24)`. The size now comes from the theme (`caspar_ops::ui::shotbox::button_size`, set by the shell from the stylesheet; Curve keeps 30 x 24).
- Buttons now use the row's own style: rgba(60,60,60,200) fill, rgba(80,80,80,200) border, 3 px corners, 11 px glyphs.
- The channel badge was a framed egui button; it is now the C++ label: 55 x 24, 10 px bold white, 3 px corners, no border.
- Rows are 30 px high and 2 px apart, and the label takes what the buttons leave and is cut there, as `QSizePolicy::Ignored` does.

## Accepted differences

- A label too long for its space ends in an ellipsis; Qt cuts it off mid-letter.
- Shared with every docked panel, left to the window chrome item (188): the
Rust dock tab is followed by a row with the panel's name and its ≡ menu, where
the C++ panel's own tab bar carries the ≡ button in its corner and has no
second title. The C++ tab pane is also a shade darker (35 against 45).

## Regenerating

How to regenerate: build the C++ client with the capture hook
(`oracle/visual_ops/build.sh <client clone>`), then run
`tests/visual/ops/run.sh <client>/build shotbox`. The fixture is
`tests/visual/ops/fixtures/shotbox/` (written by `tests/visual/ops/make_fixtures.py`); both
clients read it from the same path, with the default Flat theme on a fresh
database. See `oracle/visual_ops/README.md`.
