# When Inspector edits take effect: C++ client vs Rust (item 399)

For every Inspector field type of the C++ client (commit 073ece65): does a
value land in the item on each keystroke, on Return, when the field loses
focus, on a click or only on a drag; how many undo steps the gesture makes;
and what goes to a server for an item that is on air.

## How it is checked

`oracle/inspector_window/inspector_timing_oracle.cpp` (built by
`oracle/inspector_window/build.sh`) opens one item at a time in the real
`RundownTreeWidget` and works one field of the real `InspectorWidget` with
QTest: a click, Ctrl+A, the value a key at a time, Return, then focus leaves
for the rundown (or the same without Return; a tick box clicked; a list entry
picked; spin box arrows; a slider's groove clicked, its handle dragged, its
keys pressed). After every step it saves the rundown with File > Save and
writes the properties that changed since the step before. The cases are
`oracle/inspector_window/timing.txt`, made by `gen_timing.py` from every
one-edit case of `cases.txt` (each spin box and line edit twice: ending with
Return and ending by leaving) plus arrows, out-of-range and half-typed
numbers, fields set up by an earlier edit (`+` lines, such as the watch
folder), and the sliders: 355 cases.

The golden is `crates/caspar-ui/tests/golden/inspector_timing.golden`. The
Rust window plays the same steps with egui events in
`crates/caspar-ui/src/host/inspector_timing_tests.rs`
(`every_inspector_edit_takes_effect_when_the_original_s_does`;
`INSPECTOR_TIMING=<text>` plays only matching cases,
`INSPECTOR_TIMING_OUT=<dir>` writes the Rust transcript). Every case matches
except one listed in `inspector_timing.known` with its reason.

## What the original does

| Field | When the value lands | Source |
|---|---|---|
| Spin boxes (whole and decimal numbers) | each keystroke that leaves an acceptable number (`valueChanged`, keyboard tracking on); a half-typed `-` or `12.` writes nothing; past the maximum the last key is refused; Return and leaving add nothing | `.ui` `valueChanged` connections |
| Spin box arrows (Up/Down) | each press | `valueChanged` |
| Line edits (Label, URL, commands, paths, ...) | each keystroke (`textChanged`) | `.ui` connections |
| Notes (text boxes) | each keystroke (`textChanged`) | `InspectorMetadataWidget.cpp`, `InspectorGroupWidget.ui` |
| Fire at | Return or leaving (`editingFinished`), only once it reads as a time | `InspectorMetadataWidget::saveFireAt` |
| Gateway exit label (exit rows only) | Return or leaving (`editingFinished`); read from the source, as no case opens an exit row | `InspectorGatewayWidget::exitLabelChanged`; Rust `sections.rs` sets it on `lost_focus` |
| NDI source (typed) | Return or leaving; label and source together | `InspectorNdiInputWidget.cpp` |
| Group watch folder (typed) | Return or leaving | `InspectorGroupWidget::watchChanged` |
| Editable lists (Target, ...) | each keystroke (`currentTextChanged`/`editTextChanged`) | `.ui`, `InspectorInvokeWidget.cpp` |
| Lists, tick boxes | the pick or the click | `currentTextChanged`, `stateChanged` |
| Sliders (opacity, volume, brightness, levels, crop, fill, rotation, transform) | every change of the slider: a click on the groove pages one `pageStep` (10; rotation 1000 hundredths) towards the pointer and repeats while held; a press on the handle changes nothing until it moves; keys step `singleStep`/`pageStep`, Home/End | `valueChanged` |
| Chroma key sliders | only while the handle is dragged (`sliderMoved`): a click on the groove, the keys and the wheel move the slider but not the spin box, and the item keeps its value | `InspectorChromaWidget.ui` |

Undo: one step per field gesture, whatever the number of keystrokes
(`InspectorUndo`; random sequences are checked by item 349).

On air: no Inspector edit sends anything to a server by itself. The rundown
widgets listen to the command's setters only to redraw their rows, except
the movie's Loop tick, which sends `CALL <ch>-<layer> LOOP 0|1` while the clip
plays (`RundownMovieWidget::loopChanged`). Template data, opacity, volume and
the rest reach the server on the next Play, Update (F6) or Invoke. As the
setters are called at the same moments in both clients (above), the server
sees the same thing; what each setter does on air is checked by the
edit-while-on-air matrix (`crates/caspar-onair/tests/timeline_oracle/edits.rs`,
item 324).

## What the Rust client changed for it

- The Inspector's sliders are `caspar_widgets::Slider`, a port of `QSlider`'s
  mouse, key and wheel handling (egui's slider jumped to the press and wrote
  on it). The rotation slider has the .ui file's steps (100, 1000).
- The chroma key's sliders write only from a drag; otherwise the slider shows
  where it was moved until the spin box changes, as in the original.

Everything typed already landed at the same keystroke as in the original.
