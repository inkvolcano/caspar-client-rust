# Dialog geometry, C++ vs Rust (item 408)

Every dialog's widgets, measured instead of eyeballed: the C++ harnesses dump
each visible `QWidget` of a dialog with its rect, the Rust harnesses dump each
egui widget of the same dialog's window with its rect, and `compare.py`
matches them and reports every rect that is off by more than 1 px.

```sh
tools/visual/geometry/dialogs/run.sh ../casparcg-client   # report in target/visual/geometry-dialogs/report.md
```

| File | What it is |
|---|---|
| `qt_geometry.h` | The C++ dump, header-only: `geometryDump(dialog, scene)` writes `$GEOMETRY_OUT/<scene>.jsonl`. `tests/visual/dialogs/capture.cpp` and `tests/visual/settings/capture.cpp` call it where they grab each picture. |
| `caspar_common::geometry_dump` | The Rust dump: with `CASPAR_GEOMETRY_DUMP=<folder>` every `OsWindow` writes its window's widgets (AccessKit role, text, bounds cut to what shows) each pass; the examples name the scene with `set_scene`. |
| `compare.py` | Matches and reports (`--tol`, `--json`). |
| `run.sh` | Builds and runs both harness pairs, then the report. |

One line per widget: `kind` (button, check, radio, label, input, combo, tab,
row, header, list, image, ...), `text` (a button's or label's text, a field's
value), `for` (the label naming a field: form row, buddy, the grid cell or
row neighbour to its left in C++; the AccessKit name in Rust), and `x y w h`
in the dialog's client area in device-independent pixels. The C++ side also
writes the box a label's or check box's text is drawn in (`tx ty tw th`), as
a `QLabel` in a layout is often wider than its text, and `icon` for a button
that shows a picture.

Matching: kind and text, then the naming label, then text across the kinds
the toolkits draw differently (an egui selectable row is a button, a Qt list
row is a row), then what is left by kind in reading order. Text boxes are
compared by their middle, with 2 px of slack in width and height for the
toolkits' text measures (`docs/visual/text.md`). Buttons are compared in
full: x, y, width and height.

Notes:
- The C++ Light theme is unstyled in CMake builds (`Widgets/CMakeLists.txt`
  leaves `Stylesheets/Light` out of the resources, see `docs/visual/library.md`),
  so its numbers are Fusion's; the Rust side follows the Light sheet.
- Qt's generic Linux platform theme puts icons on standard dialog buttons;
  Windows does not. The C++ harnesses turn them off
  (`dialogbuttonbox-buttons-have-icons: 0`, as Windows shows), so the
  buttons' x and width are compared too. `VISUAL_BUTTON_ICONS=1` keeps them,
  and `compare.py --allow-icons` then lists those buttons apart.
- Only Settings, the dialogs harness's dialogs, Find/Replace and Readiness are
  covered; Rundown Versions needs an open rundown (the ops harness,
  `tests/visual/ops`) and About is item 404.
